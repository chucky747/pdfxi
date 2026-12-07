# Installed-build checks for the 0.1.11 fixes (T-0419) and the two T-0434
# re-checks (BUG-026, BUG-027).
#
# Drives the INSTALLED PDFXI viewer through UI Automation only
# (InvokePattern/Toggle/SelectionItem plus PrintWindow captures). It never moves
# the real pointer, never sends keyboard input and never edits the application:
# this host denies foreground activation (ADR 0015), so pointer-only behaviour
# is reported as SKIP with the reason `pointer_input_unavailable` instead of
# being claimed as passed.
#
# Groups:
#   BUG-011  capture of the readable note label beside the comment icon; select,
#            drag and Delete need pointer input and are explicitly SKIPped.
#   BUG-013  single `Request signature` entry point, explained card, Close placed
#            below the card's Sign button rather than in the same row.
#   BUG-014  Help lists the six task topics; the Place signature card opens the
#            placement topic.
#   BUG-012  Place signature offers typed, drawn and image placement; the hover
#            preview and click placement need pointer input and are SKIPped.
#   BUG-010  entering Edit text does not start OCR or touch the document; the
#            annotation set from `pdfxi annotate list` and the file hash are
#            unchanged.
#   BUG-026  the Request signature card frame is inside the viewer CLIENT rect
#            with no tolerance (the old check allowed an 8 px title-bar slack on
#            the outer window rect, which is exactly the 150% overflow).
#   BUG-027  two version-specific fixtures force the old destructive
#            editable-OCR branch: a vector-highlight page (yellow `re f` bars
#            with no text operators) and a Form-XObject text page. The old
#            0.1.10 rule (`!page_has_text`) started editable OCR on both; 0.1.11
#            refuses the first with the "content that OCR would replace" status
#            and treats the second as a text page. Neither may be rewritten, the
#            document may not go dirty, and the yellow highlight must still be
#            visible in the after capture (sampled pixel count).
#
# At 1600x1000 PIXELS (1067x667 points at this host's 150% scale) the Request
# signature card bounds its own body and pins its Close row, and the Help window
# lists the six task topics in its opening view. Those layouts are asserted in
# place and captured at 1600x1000 without resizing the window and without
# scrolling or reopening Help.
#
# T-0441 two-size Close/Sign measurement: the bounded-layout proof stays at that
# 1600x1000-pixel client (strict frame check, no tolerance), but the
# `Close is below the Sign button` row assertion is measured in a 1600x1000-POINT
# client (2400x1500 pixels at 150%). At 667 points tall the `Sign` button opens
# below the fold and egui reports its layout rect to UI Automation even while it
# is scrolled out of the body clip, so the small-size comparison measures the
# opening scroll position rather than the card's row layout. The logical-size
# card is opened in a fresh 2400x1500-pixel viewer because `egui::Window`
# remembers the size it was first shown at (`max_height` only caps growth), so
# resizing an already-open card leaves it at the smaller size. The frame is
# re-asserted at the logical size before the row comparison, and no tolerance is
# reintroduced at either size.
#
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/installed-0.1.11-check.ps1
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/installed-0.1.11-check.ps1 `
#     -Exe "$env:LOCALAPPDATA\Programs\PDFXI\pdfxi-ui.exe" -OutDir docs/evidence/release/T-0415
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/installed-0.1.11-check.ps1 -FixturesOnly
#     (writes fixtures/e2e/bug010/*.pdf deterministically and prints their hashes)
#
# The BUG-010 fixtures are generated here rather than committed so their exact
# operators are reviewable: any `Tj`/`TJ` would make a page a text page and
# bypass the gate, which is what invalidated the old annotated.pdf check.
#
# It prints one PASS/FAIL/SKIP line per assertion, then a summary. The exit code
# is non-zero only when an assertion FAILs (skips alone still exit 0), which is
# what this host can prove.

[CmdletBinding()]
param(
    [string]$Exe = '',
    [string]$Cli = '',
    [string]$PdfiumPath = '',
    [string]$FixtureDir = '',
    [string]$OutDir = '',
    [int]$WaitMs = 3500,
    [string]$RepoRoot = '',
    [switch]$FixturesOnly
)

$ErrorActionPreference = 'Stop'
# The default is the repository root above scripts/. `-RepoRoot` exists so the
# staged copy under orchestration/blockers can be run from review without
# guessing a wrong root.
$root = if ($RepoRoot) { [System.IO.Path]::GetFullPath($RepoRoot) } else { Split-Path $PSScriptRoot -Parent }
if (-not $Exe) { $Exe = Join-Path $env:LOCALAPPDATA 'Programs\PDFXI\pdfxi-ui.exe' }
if (-not $Cli) { $Cli = Join-Path (Split-Path $Exe -Parent) 'pdfxi.exe' }
if (-not $FixtureDir) {
    # A fixture-only run must never write under release evidence; keep its
    # default fixture directory beside the scratch log under target\tmp.
    $FixtureDir = if ($FixturesOnly) { Join-Path $root 'target\tmp\installed-0.1.11-check-fixtures\fixtures' } else { Join-Path $root 'docs\evidence\release\T-0415\fixtures' }
}
if (-not $OutDir) {
    # A fixture-only run must never rewrite release evidence; keep its scratch
    # log under target\tmp unless the caller names a directory explicitly.
    $OutDir = if ($FixturesOnly) { Join-Path $root 'target\tmp\installed-0.1.11-check-fixtures' } else { Join-Path $root 'docs\evidence\release\T-0415' }
}
$Bug010Dir = Join-Path $root 'fixtures\e2e\bug010'
$OutDir = [System.IO.Path]::GetFullPath($OutDir)
$FixtureDir = [System.IO.Path]::GetFullPath($FixtureDir)
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
New-Item -ItemType Directory -Force -Path $FixtureDir | Out-Null

$script:Passes = 0
$script:Failures = 0
$script:Skips = 0
$script:Log = Join-Path $OutDir 'installed-0.1.11-check.log'
Remove-Item -LiteralPath $script:Log -Force -ErrorAction SilentlyContinue

function Write-CheckPass {
    param([string]$Message)
    $script:Passes++
    $line = "PASS $Message"
    Write-Output $line
    Add-Content -LiteralPath $script:Log -Value $line
}

function Write-CheckFail {
    param([string]$Message)
    $script:Failures++
    $line = "FAIL $Message"
    Write-Output $line
    Add-Content -LiteralPath $script:Log -Value $line
}

function Write-CheckSkip {
    param([string]$Message)
    $script:Skips++
    $line = "SKIP $Message"
    Write-Output $line
    Add-Content -LiteralPath $script:Log -Value $line
}

function Write-Diagnostics {
    # On a missing selector, paste the tree lines that mention the wanted name
    # so the selector can be corrected against the real accessible name.
    param([string]$Pattern)
    Write-Output "  -- tree lines matching /$Pattern/ --"
    try {
        @(Tree -Match $Pattern -MaxDepth 14) | Where-Object { $_ -notmatch '^TREE nodes=' } |
            ForEach-Object { Write-Output "  $_" }
    } catch {
        Write-Output "  (tree dump failed: $($_.Exception.Message))"
    }
}

function Get-Hits {
    param([string]$Name, [switch]$Regex, [string]$Type = '')
    $hits = Find-El -Name $Name -Regex:$Regex -Type $Type
    if ($null -eq $hits) { return @() }
    return @($hits)
}

function Assert-El {
    param([string]$Label, [string]$Name, [switch]$Regex, [string]$Type = '')
    $hits = @(Get-Hits -Name $Name -Regex:$Regex -Type $Type)
    if ($hits.Count -gt 0) {
        Write-CheckPass $Label
        return
    }
    $suffix = ''
    if (-not [string]::IsNullOrEmpty($Type)) { $suffix = " of type $Type" }
    Write-CheckFail "$Label (no element matching '$Name'$suffix)"
    Write-Diagnostics ([regex]::Escape($Name))
    return
}

function Test-TreeAny {
    # Tree always appends its own "TREE nodes=N" summary, so it must never count
    # as a match. Filtering it is what makes the waits meaningful.
    param([string]$Pattern)
    $lines = @(Tree -Match $Pattern | Where-Object { $_ -notmatch '^TREE nodes=' })
    return ($lines.Count -gt 0)
}

function Wait-TreePattern {
    # Same shape as ui-smoke.ps1: poll the accessibility tree for text.
    param([string]$Pattern, [int]$Seconds = 12)
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        if (-not @(Get-UiProc).Count) { return $false }
        try { if (Test-TreeAny $Pattern) { return $true } } catch { }
        Start-Sleep -Milliseconds 250
    }
    return $false
}

function Wait-TreeGone {
    param([string]$Pattern, [int]$Seconds = 8)
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        try { if (-not (Test-TreeAny $Pattern)) { return $true } } catch { return $true }
        Start-Sleep -Milliseconds 250
    }
    return $false
}

function Invoke-ElChecked {
    # Invoke through UI Automation and report the harness line; the caller
    # asserts the resulting UI, so a silent no-op cannot pass.
    param([string]$Message, [string]$Name, [switch]$Regex, [string]$Type = '', [int]$Index = 0)
    $hits = @(Get-Hits -Name $Name -Regex:$Regex -Type $Type)
    if (-not $hits.Count) {
        Write-CheckFail "$Message (element '$Name' not found)"
        Write-Diagnostics ([regex]::Escape($Name))
        return
    }
    $line = Invoke-El -Name $Name -Regex:$Regex -Type $Type -Index $Index
    Write-Output "  $line"
    Add-Content -LiteralPath $script:Log -Value "  $line"
    if ($line -match 'via=none') {
        Write-CheckFail "$Message (no Invoke/Toggle/SelectionItem pattern)"
        return
    }
    return $true
}

function Get-ChildElement {
    # First descendant of $Parent with this accessible name and control type.
    param($Parent, [string]$Name, [string]$Type = '')
    if ($null -eq $Parent) { return $null }
    try {
        $all = $Parent.FindAll(
            [System.Windows.Automation.TreeScope]::Descendants,
            [System.Windows.Automation.Condition]::TrueCondition
        )
    } catch { return $null }
    foreach ($el in $all) {
        try {
            if ($el.Current.Name -ne $Name) { continue }
            if ($Type) {
                $t = $el.Current.ControlType.ProgrammaticName -replace '^ControlType\.', ''
                if ($t -ne $Type) { continue }
            }
            return $el
        } catch { }
    }
    return $null
}

function Invoke-Element {
    # Activate one UIA element (scoped to a card when several share a name) and
    # report which pattern was used.
    param($El, [string]$Label)
    if ($null -eq $El) { Write-Output "  INVOKE $Label -> NOT FOUND"; return }
    $p = $null
    if ($El.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$p)) {
        $p.Invoke(); Start-Sleep -Milliseconds 700; Write-Output "  INVOKE $Label via=Invoke"; return
    }
    if ($El.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern, [ref]$p)) {
        $p.Toggle(); Start-Sleep -Milliseconds 700; Write-Output "  INVOKE $Label via=Toggle"; return
    }
    if ($El.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern, [ref]$p)) {
        $p.Select(); Start-Sleep -Milliseconds 700; Write-Output "  INVOKE $Label via=Select"; return
    }
    Write-Output "  INVOKE $Label via=none"
}

function Take-Shot {
    param([string]$Name, [string]$Label)
    $line = Shot -Name $Name
    Write-Output "  $line"
    Add-Content -LiteralPath $script:Log -Value $line
    if (Test-Path -LiteralPath (Join-Path $OutDir ($Name + '.png'))) {
        Write-CheckPass "$Label ($Name.png)"
        return
    }
    Write-CheckFail "$Label capture missing: $Name.png"
    return
}

function New-Bug010FixturePdf {
    # Write one deterministic BUG-010 fixture with a valid xref table.
    #
    # The two kinds differ in which automatic-OCR gate branch they exercise:
    #
    #   vector-highlight  a yellow `re f` bar and black `re f` rules standing in
    #                     for text. There is no `Tj`, no font and no XObject, so
    #                     both the run model and the PDFium text layer see an
    #                     empty page and only the content-stream check can stop
    #                     OCR. 0.1.11 returns HasReplaceableContent.
    #   form-xobject      a yellow `re f` bar plus a Form XObject that paints
    #                     real Helvetica text. The run model scans only the
    #                     page's own /Contents and sees no text, so the old
    #                     `!page_has_text` rule started editable OCR; 0.1.11
    #                     reads the text layer (HasText) and arms text editing.
    #
    # Both are exactly the pages the 0.1.10 build destroyed: its only test was
    # `!page_has_text`. Bodies are ASCII, so character offsets are byte offsets.
    param(
        [Parameter(Mandatory)][ValidateSet('vector-highlight', 'form-xobject')][string]$Kind,
        [Parameter(Mandatory)][string]$Path
    )
    # Two highlight bars over two lines of "text", in PDF bottom-up points.
    $highlight = "q`n1 1 0 rg`n72 656 420 24 re`nf`nQ`nq`n1 1 0 rg`n72 596 300 24 re`nf`nQ`n"
    $bars = ''
    # Eight short rules per line: the black marks that read as body text.
    $line1 = @(76, 112, 150, 196, 240, 282, 324, 366, 410)
    foreach ($x in $line1) { $bars += "q`n0 0 0 rg`n$x 664 28 3 re`nf`nQ`n" }
    $line2 = @(76, 120, 168, 214, 268, 316)
    foreach ($x in $line2) { $bars += "q`n0 0 0 rg`n$x 604 28 3 re`nf`nQ`n" }

    $catalog = '<< /Type /Catalog /Pages 2 0 R >>'
    $pages = '<< /Type /Pages /Kids [3 0 R] /Count 1 >>'
    if ($Kind -eq 'vector-highlight') {
        $content = $highlight + $bars
        $page = '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << >> /Contents 4 0 R >>'
        $objects = @($catalog, $pages, $page, $null)
    } else {
        $content = $highlight + "q`n/Fm0 Do`nQ`n"
        $form = "BT`n/F1 16 Tf`n76 662 Td`n(Net value for discussion purposes only)`nTj`nET`n"
        $page = '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /XObject << /Fm0 5 0 R >> >> /Contents 4 0 R >>'
        $formDict = '<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >> >> >> /Length ' + $form.Length + ' >>'
        $objects = @($catalog, $pages, $page, $null, ($formDict + "`nstream`n" + $form + 'endstream'))
    }
    $objects[3] = ('<< /Length ' + $content.Length + ' >>' + "`nstream`n" + $content + 'endstream')

    $header = "%PDF-1.4`n% PDFXI BUG-010 fixture (" + $Kind + ")`n"
    $body = ''
    $offsets = @()
    for ($i = 0; $i -lt $objects.Count; $i++) {
        $offsets += ($header.Length + $body.Length)
        $body += ('{0} 0 obj' -f ($i + 1)) + "`n" + $objects[$i] + "`nendobj`n"
    }
    $xrefOffset = $header.Length + $body.Length
    $xref = "xref`n0 $($objects.Count + 1)`n0000000000 65535 f `n"
    foreach ($offset in $offsets) { $xref += ('{0:D10} 00000 n ' -f $offset) + "`n" }
    $trailer = "trailer`n<< /Size $($objects.Count + 1) /Root 1 0 R >>`nstartxref`n$xrefOffset`n%%EOF`n"

    $parent = Split-Path $Path -Parent
    if ($parent) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
    [System.IO.File]::WriteAllText($Path, $header + $body + $xref + $trailer, [System.Text.Encoding]::ASCII)
}

function Assert-Bug010Fixtures {
    # Generate (or verify) both fixtures. The paths land in `$script:Bug010`
    # (`vector-highlight`, `form-xobject`) so the function's output stays text.
    $script:Bug010 = [ordered]@{
        'vector-highlight' = Join-Path $Bug010Dir 'vector-highlight.pdf'
        'form-xobject'     = Join-Path $Bug010Dir 'form-xobject-text.pdf'
    }
    foreach ($kind in @($script:Bug010.Keys)) {
        $path = $script:Bug010[$kind]
        if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
            New-Bug010FixturePdf -Kind $kind -Path $path
            Write-Output "  generated fixture $path"
        }
        $hash = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash
        Write-Output "  fixture $path SHA-256 $hash"
        if ($script:Log) { Add-Content -LiteralPath $script:Log -Value "  fixture $path SHA-256 $hash" }
        if ($FixturesOnly) {
            $bytes = [System.IO.File]::ReadAllText($path, [System.Text.Encoding]::ASCII)
            $hasText = ($bytes -match '(?m)\b(Tj|TJ)\b')
            Write-Output "    page/text operators present: $hasText"
        }
    }
}

function Get-EditStatusText {
    # Read the status line the Edit PDF card writes after `Edit text`. The
    # refusal status does not start with `Edit PDF:`, so both shapes are
    # accepted here and the caller asserts the expected one.
    # The refusal is anchored to the status start and accepts the current
    # "text or vector content" wording, not an arbitrary status string.
    param([int]$Seconds = 8)
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        foreach ($pattern in @(
            '^Edit PDF: ',
            '^OCR page [0-9]+:',
            '^This page has (text or vector )?content that OCR would replace'
        )) {
            $hits = @(Get-Hits -Name $pattern -Regex -Type Text)
            if ($hits.Count -gt 0) { return $hits[0].Current.Name }
        }
        Start-Sleep -Milliseconds 300
    }
    return $null
}

function Get-ViewerClientRect {
    # The egui client area in screen pixels. The card's UIA rect is in screen
    # coordinates, but "inside the viewer" must mean inside the client, not the
    # outer native window with its title bar and borders: the old check compared
    # against the outer rect with an 8 px tolerance, which is what let the
    # 150% overflow pass (BUG-026).
    $hwnd = Get-UiWin
    $r = New-Object RvW+RECT
    [void][RvW]::GetClientRect($hwnd, [ref]$r)
    $topLeft = New-Object RvW+POINT; $topLeft.X = $r.L; $topLeft.Y = $r.T
    [void][RvW]::ClientToScreen($hwnd, [ref]$topLeft)
    $bottomRight = New-Object RvW+POINT; $bottomRight.X = $r.R; $bottomRight.Y = $r.B
    [void][RvW]::ClientToScreen($hwnd, [ref]$bottomRight)
    @{ L = $topLeft.X; T = $topLeft.Y; R = $bottomRight.X; B = $bottomRight.Y; W = ($bottomRight.X - $topLeft.X); H = ($bottomRight.Y - $topLeft.Y) }
}

function Wait-ViewerClientSize {
    # T-0441: poll until the egui client really reports the requested pixel size.
    # A resize is asynchronous (winit -> egui -> UIA), so the logical-size
    # measurement waits for the client instead of assuming a fixed sleep. Returns
    # the settled client rect, or $null when the size was not reached.
    param(
        [Parameter(Mandatory)][int]$Width,
        [Parameter(Mandatory)][int]$Height,
        [int]$Seconds = 15
    )
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        $client = Get-ViewerClientRect
        if (($client.W -ge $Width - 2) -and ($client.H -ge $Height - 2)) { return $client }
        Start-Sleep -Milliseconds 250
    }
    return $null
}

function Get-SignCardGeometry {
    # T-0441: read the Sign card's live UIA elements and rects. Called at each
    # size because egui rebuilds its AccessKit tree on relayout, so handles
    # captured before a resize can go stale.
    $win = @(Get-Hits -Name 'Sign' -Type Window) | Select-Object -First 1
    if ($null -eq $win) { return $null }
    $closeEl = Get-ChildElement -Parent $win -Name 'Close' -Type Button
    $signEl = Get-ChildElement -Parent $win -Name 'Sign' -Type Button
    if ($null -eq $closeEl -or $null -eq $signEl) { return $null }
    @{
        Window = $win
        Close = $closeEl
        Sign = $signEl
        Card = $win.Current.BoundingRectangle
        CloseRect = $closeEl.Current.BoundingRectangle
        SignRect = $signEl.Current.BoundingRectangle
    }
}

function Wait-SignCardGeometry {
    # T-0441: wait until the Sign card geometry is identical across two samples,
    # so the frame and row assertions are made on a settled layout rather than
    # mid-relayout.
    param([int]$Seconds = 10)
    $deadline = (Get-Date).AddSeconds($Seconds)
    $previous = ''
    while ((Get-Date) -lt $deadline) {
        $geo = Get-SignCardGeometry
        if ($null -ne $geo) {
            $stamp = '{0},{1},{2},{3},{4},{5}' -f $geo.Card.Left, $geo.Card.Top, $geo.Card.Right, $geo.Card.Bottom, $geo.CloseRect.Top, $geo.SignRect.Top
            if ($stamp -eq $previous) { return $geo }
            $previous = $stamp
        }
        Start-Sleep -Milliseconds 300
    }
    return (Get-SignCardGeometry)
}

function Open-SignCard {
    # T-0441: open the Sign card from the command bar at the current layout and
    # wait until its first field is in the tree.
    $index = Get-CommandBarIndex -Name 'Request signature'
    if ($index -lt 0) { return $false }
    $line = Invoke-El -Name 'Request signature' -Type Button -Index $index
    Write-Output "  $line"
    Add-Content -LiteralPath $script:Log -Value "  $line"
    return (Wait-TreePattern 'Recipient email' -Seconds 10)
}

function Get-HighlightPixelCount {
    # Count strongly yellow samples (the fixture's `1 1 0` highlight). The shell
    # accent is red and the page is neutral, so only the painted highlight can
    # match. Sampling every second pixel keeps the check fast.
    param([Parameter(Mandatory)][string]$Path)
    $bmp = [System.Drawing.Bitmap]::FromFile($Path)
    try {
        $count = 0
        for ($y = 0; $y -lt $bmp.Height; $y += 2) {
            for ($x = 0; $x -lt $bmp.Width; $x += 2) {
                $c = $bmp.GetPixel($x, $y)
                if ($c.R -ge 200 -and $c.G -ge 200 -and $c.B -le 100) { $count++ }
            }
        }
        return $count
    } finally {
        $bmp.Dispose()
    }
}

function Wait-WindowGone {
    # Poll the UIA window list for an egui window node by exact name. The tree
    # text also contains status lines such as "Edit PDF: click the text to
    # edit", so a plain text match can never prove the card closed.
    param([Parameter(Mandatory)][string]$Name, [int]$Seconds = 6)
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        if (@(Get-Hits -Name $Name -Type Window).Count -eq 0) { return $true }
        Start-Sleep -Milliseconds 250
    }
    return $false
}

function Assert-NoDirtyMarker {
    # The window title and the open tab must keep no unsaved-change marker.
    param([Parameter(Mandatory)][string]$DocumentName, [Parameter(Mandatory)][string]$Label)
    $title = [RvW]::Title((Get-UiWin))
    Write-Output "  window title: '$title'"
    Add-Content -LiteralPath $script:Log -Value "  window title: '$title'"
    $dirtyTab = @(Get-Hits -Name ([regex]::Escape($DocumentName) + ' \*$') -Regex)
    if ($title -notmatch '\*|\u2022' -and $dirtyTab.Count -eq 0) {
        Write-CheckPass $Label
        return
    }
    Write-CheckFail "an unsaved-change marker is showing (title '$title', dirty tabs $($dirtyTab.Count))"
}

function Assert-NoOcrJob {
    param([Parameter(Mandatory)][string]$Label)
    $ocr = @(Tree -Match 'Text "OCR page [0-9]+:' | Where-Object { $_ -notmatch '^TREE nodes=' })
    if ($ocr.Count -eq 0) {
        Write-CheckPass $Label
        return
    }
    Write-CheckFail "an OCR job status appeared: $($ocr[0])"
}

function Invoke-Bug010FixtureCheck {
    # BUG-027: one version-specific fixture through Edit PDF -> Edit text.
    #
    # The check proves three things the old annotated.pdf check could not:
    #   1. the fixture really forces the gate (no page text for the vector page,
    #      no run-model text for the form page), so the pre-fix build would have
    #      started destructive editable OCR;
    #   2. 0.1.11 reports the expected status and starts no OCR job;
    #   3. the file and the yellow highlight are unchanged after the mode is
    #      entered and left, captured with the card dismissed so it cannot hide
    #      the highlight.
    param(
        [Parameter(Mandatory)][string]$Kind,
        [Parameter(Mandatory)][string]$Path,
        [Parameter(Mandatory)][string]$ExpectedStatusPattern,
        [Parameter(Mandatory)][string]$ExpectedStatusLabel
    )
    $name = [System.IO.Path]::GetFileName($Path)
    $beforeHash = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash
    Start-CheckUi -Tag "bug-010-$Kind" -Pdf $Path
    Start-Sleep -Milliseconds 700
    Take-Shot -Name "bug-010-$Kind-before" -Label "captured $name before Edit text (card dismissed)"
    $beforePixels = Get-HighlightPixelCount -Path (Join-Path $OutDir "bug-010-$Kind-before.png")
    if ($beforePixels -ge 200) {
        Write-CheckPass "the $Kind fixture paints a visible yellow highlight before Edit text ($beforePixels sampled pixels)"
    } else {
        Write-CheckFail "the $Kind fixture shows no yellow highlight before Edit text ($beforePixels sampled pixels)"
    }

    if (Invoke-ElChecked -Message 'Edit opens the Edit PDF card' -Name 'Edit' -Type Button) {
        if (Wait-TreePattern 'Edit text' -Seconds 8) {
            Write-CheckPass "$Kind : Edit PDF card offers Edit text"
            $line = Invoke-El -Name 'Edit text' -Type Button -Index 0
            Write-Output "  $line"
            Add-Content -LiteralPath $script:Log -Value "  $line"
        } else {
            Write-CheckFail "$Kind : Edit PDF card did not offer Edit text"
            Write-Diagnostics 'Edit'
        }
    }
    $status = Get-EditStatusText -Seconds 8
    if ($status) {
        Write-Output "  status: $status"
        Add-Content -LiteralPath $script:Log -Value "  status: $status"
        if ($status -match $ExpectedStatusPattern) {
            Write-CheckPass "$Kind : $ExpectedStatusLabel '$status'"
        } else {
            Write-CheckFail "$Kind : unexpected Edit text status (wanted /$ExpectedStatusPattern/): '$status'"
        }
    } else {
        Write-CheckFail "$Kind : could not read a status line after Edit text"
        Write-Diagnostics 'status|Edit PDF'
    }
    Assert-NoOcrJob -Label "$Kind : no OCR job started after Edit text"
    Assert-NoDirtyMarker -DocumentName $name -Label "$Kind : the window and tab show no unsaved-change marker"

    # Dismiss the card so the after capture shows the page, not the panel.
    $editWin = @(Get-Hits -Name 'Edit PDF' -Type Window) | Select-Object -First 1
    $doneEl = Get-ChildElement -Parent $editWin -Name 'Done' -Type Button
    if ($null -ne $doneEl) {
        Invoke-Element $doneEl 'Done (Edit PDF)'
    } else {
        $line = Invoke-El -Name 'Done' -Type Button -Index 0
        Write-Output "  $line (fallback: Edit PDF window node not found)"
    }
    if (Wait-WindowGone -Name 'Edit PDF' -Seconds 6) {
        Write-CheckPass "$Kind : the Edit PDF card closes from Done"
    } else {
        Write-CheckFail "$Kind : the Edit PDF card did not close"
    }
    Start-Sleep -Milliseconds 500
    Take-Shot -Name "bug-010-$Kind-after" -Label "captured $name after Edit text (card dismissed)"
    $afterPixels = Get-HighlightPixelCount -Path (Join-Path $OutDir "bug-010-$Kind-after.png")
    if ($beforePixels -gt 0 -and $afterPixels -ge [int]($beforePixels * 0.9)) {
        Write-CheckPass "$Kind : the yellow highlight is still visible after Edit text ($afterPixels sampled pixels, before $beforePixels)"
    } else {
        Write-CheckFail "$Kind : the yellow highlight changed after Edit text ($afterPixels sampled pixels, before $beforePixels)"
    }
    $afterHash = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash
    if ($afterHash -eq $beforeHash) {
        Write-CheckPass "$Kind : the fixture bytes are unchanged after entering Edit text"
    } else {
        Write-CheckFail "$Kind : the fixture bytes changed ($afterHash)"
    }
}

function Close-EguiWindow {
    # Close one egui window (Help) by activating its own title-bar `Close window`
    # button, scoped to that window's subtree so an open card behind it is not
    # the one that closes.
    param([string]$Title)
    $wins = @(Get-Hits -Name $Title -Type Window)
    foreach ($w in $wins) {
        $el = Get-ChildElement -Parent $w -Name 'Close window' -Type Button
        if ($null -ne $el) {
            Invoke-Element $el "Close window (in '$Title')"
            return $true
        }
    }
    $closers = @(Get-Hits -Name 'Close window' -Type Button)
    if ($closers.Count -eq 1) {
        $line = Invoke-El -Name 'Close window' -Type Button -Index 0
        Write-Output "  $line (fallback: '$Title' window node not found)"
        return
    }
    return $false
}

function Invoke-CliText {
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

function Start-CheckUi {
    # Width/Height are physical pixels for the native window. The default
    # 1600x1000 is the client every bounded-layout assertion is measured at;
    # T-0441 starts one extra viewer at 2400x1500 (1600x1000 points at 150%) for
    # the logical-size Close/Sign row measurement.
    param([string]$Tag, [string]$Pdf = '', [int]$Width = 1600, [int]$Height = 1000)
    Stop-Ui -Force -WaitMs 1500 | Out-Null
    Start-Sleep -Milliseconds 400
    if (-not $Pdf) { $Pdf = Join-Path $FixtureDir 'annotated.pdf' }
    $line = Start-Ui -ArgList @("`"$Pdf`"") -WaitMs $WaitMs -Width $Width -Height $Height
    Write-Output "  $line"
    Add-Content -LiteralPath $script:Log -Value $line
    if (-not @(Get-UiProc).Count) { throw "viewer did not stay alive for $Tag" }
    $name = [System.IO.Path]::GetFileName($Pdf)
    if (-not (Wait-TreePattern ([regex]::Escape($name)) -Seconds 15)) {
        throw "$name did not appear in the viewer for $Tag"
    }
    Add-Content -LiteralPath $script:Log -Value ((Get-AllUiWins | Out-String))
}

function Close-SmokeUi {
    param([string]$Tag)
    Stop-Ui -WaitMs 6000 | Out-Null
    if (@(Get-UiProc).Count) {
        Write-CheckFail "$Tag viewer did not close on WM_CLOSE"
        @(Get-UiProc) | Stop-Process -Force -ErrorAction SilentlyContinue
    } else {
        Write-CheckPass "$Tag viewer closed on WM_CLOSE"
    }
}

function Get-CommandBarIndex {
    # Index (in FindAll order, which Invoke-El uses) of the top command-bar
    # button with this name. The Tools panel can carry a same-named row lower
    # on the window, so the topmost hit is the command bar.
    param([string]$Name)
    $hits = @(Get-Hits -Name $Name -Type Button)
    $origin = Get-WinOrigin (Get-UiWin)
    for ($i = 0; $i -lt $hits.Count; $i++) {
        $r = $hits[$i].Current.BoundingRectangle
        if ((-not $r.IsEmpty) -and (($r.Top - $origin[1]) -lt 160)) { return $i }
    }
    return -1
}

function Assert-HelpTopics {
    # The six task topics the Help window must list, each by its exact
    # accessible name.
    param([string]$Label)
    $topics = @(
        'Task: edit text',
        'Task: comment on a page',
        'Task: place a signature',
        'Task: request a signature',
        'Task: fill a form',
        'Task: redact'
    )
    $missing = @()
    foreach ($topic in $topics) {
        if (-not (Wait-TreePattern ([regex]::Escape($topic)) -Seconds 6)) { $missing += $topic }
    }
    if ($missing.Count -eq 0) {
        Write-CheckPass $Label
        return
    }
    Write-CheckFail "$Label (missing: $($missing -join '; '))"
    Write-Diagnostics 'Task:'
    return $false
}

function Get-ViewerRect {
    # Native window rect in screen pixels; the bounded-layout assertions compare
    # UIA rectangles against it so a card cannot be reported inside while it is
    # actually clipped by the viewer window.
    $r = New-Object RvW+RECT
    [void][RvW]::GetWindowRect((Get-UiWin), [ref]$r)
    return @{ L = $r.L; T = $r.T; R = $r.R; B = $r.B; W = ($r.R - $r.L); H = ($r.B - $r.T) }
}

function Get-DescendantWhere {
    # First descendant of $Parent for which the predicate returns true. Used for
    # names that are not exact accessible labels.
    param($Parent, [scriptblock]$Predicate)
    if ($null -eq $Parent) { return $null }
    try {
        $all = $Parent.FindAll(
            [System.Windows.Automation.TreeScope]::Descendants,
            [System.Windows.Automation.Condition]::TrueCondition
        )
    } catch { return $null }
    foreach ($el in $all) {
        try { if (& $Predicate $el) { return $el } } catch { }
    }
    return $null
}

function Assert-HelpTopicsVisible {
    # BUG-016: the six task topics must be inside the Help window and the viewer
    # on open, without scrolling or reopening. Each topic's UIA rect is compared
    # with both the Help window and the viewer rect.
    param([string]$Label)
    $topics = @(
        'Task: edit text',
        'Task: comment on a page',
        'Task: place a signature',
        'Task: request a signature',
        'Task: fill a form',
        'Task: redact'
    )
    $helpWin = @(Get-Hits -Name 'PDFXI help' -Type Window) | Select-Object -First 1
    if ($null -eq $helpWin) {
        Write-CheckFail "$Label (Help window not found)"
        Write-Diagnostics 'PDFXI help|Task:'
        return
    }
    $viewer = Get-ViewerRect
    $helpRect = $helpWin.Current.BoundingRectangle
    $missing = @()
    $outside = @()
    $highest = [int]::MaxValue
    $lowest = 0
    foreach ($topic in $topics) {
        $el = Get-ChildElement -Parent $helpWin -Name $topic -Type Button
        if ($null -eq $el) { $el = Get-ChildElement -Parent $helpWin -Name $topic }
        if ($null -eq $el) { $missing += $topic; continue }
        $r = $el.Current.BoundingRectangle
        if ($r.Top -lt $helpRect.Top -or $r.Bottom -gt $helpRect.Bottom -or
            $r.Top -lt $viewer.T -or $r.Bottom -gt $viewer.B) {
            $outside += ("$topic y=$([int]$r.Top)..$([int]$r.Bottom)")
        }
        if ($r.Top -lt $highest) { $highest = [int]$r.Top }
        if ($r.Bottom -gt $lowest) { $lowest = [int]$r.Bottom }
    }
    if ($missing.Count -eq 0 -and $outside.Count -eq 0) {
        Write-CheckPass "$Label (six topics y=$highest..$lowest inside help window y=$([int]$helpRect.Top)..$([int]$helpRect.Bottom) and viewer y=$($viewer.T)..$($viewer.B))"
        return
    }
    Write-CheckFail "$Label (missing: $($missing -join '; '); outside the visible region: $($outside -join '; '))"
    Write-Diagnostics 'Task:'
    return $false
}

# --- preconditions ---------------------------------------------------------

$pdf = Join-Path $FixtureDir 'annotated.pdf'
# BUG-027: the two version-specific fixtures. They are generated on first use
# so their exact operators are reviewable in this file; see
# New-Bug010FixturePdf. This runs before any viewer/annotated.pdf requirement,
# so `-FixturesOnly` can regenerate them on a clean machine.
Assert-Bug010Fixtures
if ($FixturesOnly) {
    Write-Output "BUG-010 fixtures ready under $Bug010Dir"
    exit 0
}
if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) { throw "viewer not found: $Exe" }
if (-not (Test-Path -LiteralPath $Cli -PathType Leaf)) { throw "CLI not found: $Cli" }
# Stop before the first viewer window when the viewer cannot load PDFium.
# -FixturesOnly exits above and still needs no viewer or DLL.
. (Join-Path $PSScriptRoot 'pdfium-preflight.ps1')
$PdfiumPath = Assert-ViewerPdfium -Exe $Exe -PdfiumPath $PdfiumPath
if (-not (Test-Path -LiteralPath $pdf -PathType Leaf)) {
    $source = Join-Path $root 'target\lanes\author\t0230-out\annotated.pdf'
    if (Test-Path -LiteralPath $source -PathType Leaf) {
        Copy-Item -LiteralPath $source -Destination $pdf -Force
        Write-Output "  copied fixture from $source"
    } else {
        throw "fixture not found: $pdf (and no $source to copy)"
    }
}
$Exe = (Resolve-Path -LiteralPath $Exe).Path
$Cli = (Resolve-Path -LiteralPath $Cli).Path

$expectedHash = '8544F96F3C1B19ED20618172E38C4A100C245CB0DB40380F9EF32676E9C38353'
$actualHash = (Get-FileHash -LiteralPath $pdf -Algorithm SHA256).Hash
Write-Output "  fixture $pdf SHA-256 $actualHash"
Add-Content -LiteralPath $script:Log -Value "fixture $pdf SHA-256 $actualHash"
if ($actualHash -eq $expectedHash) {
    Write-CheckPass 'fixture annotated.pdf SHA-256 matches the recorded hash'
} else {
    Write-CheckFail "fixture annotated.pdf SHA-256 is $actualHash, expected $expectedHash"
}

# Dot-source the shared harness AFTER the output directory is known, then point
# it at the installed pair and the evidence directory.
. (Join-Path $root 'scripts\ui-harness.ps1')
$script:RvUi = $Exe
$script:RvCli = $Cli
$script:RvDir = $OutDir

# The annotation set evidence comes from the file, not from the viewer.
$annotateBefore = Invoke-CliText -Arguments @('annotate', 'list', $pdf)
Add-Content -LiteralPath $script:Log -Value "annotate list (before):`n$($annotateBefore.Text)"
if ($annotateBefore.ExitCode -eq 0 -and $annotateBefore.Text -match 'annotations: 3') {
    Write-CheckPass 'fixture lists the note, highlight and reply through the CLI'
} else {
    Write-CheckFail "fixture annotation listing failed: $($annotateBefore.Text.Trim())"
}

try {
    # --- BUG-011 capture, then BUG-013 ------------------------------------
    try {
        Start-CheckUi -Tag 'bug-011/013'
        Take-Shot -Name 'bug-011-note-preview' -Label 'captured the open document for the readable note label'
        Write-CheckSkip 'BUG-011 note select, drag and Delete: pointer_input_unavailable (covered by comments.rs widget tests hit_test_selects_the_topmost_note_at_its_rect, a_one_point_screen_wiggle_selects_without_moving, thread_root_owns_the_hit_test_label_drag_and_delete, dragging_a_note_persists_the_new_position_after_reopen, delete_removes_only_the_selected_note, overlay_labels_stay_short_for_short_and_long_notes)'

        # BUG-013: one entry point named Request signature in the command bar,
        # and no button named exactly `Sign` before the card is open.
        $hits = @(Get-Hits -Name 'Request signature' -Type Button)
        $win = Get-UiWin
        $origin = Get-WinOrigin $win
        $barIndex = -1
        for ($i = 0; $i -lt $hits.Count; $i++) {
            $r = $hits[$i].Current.BoundingRectangle
            if ((-not $r.IsEmpty) -and (($r.Top - $origin[1]) -lt 160)) { $barIndex = $i; break }
        }
        if ($barIndex -ge 0) {
            $barRect = $hits[$barIndex].Current.BoundingRectangle
            Write-CheckPass "command bar has a 'Request signature' button at ($([int]$barRect.X),$([int]$barRect.Y))"
        } else {
            Write-CheckFail 'command bar has no Request signature button'
            Write-Diagnostics 'Request signature'
        }
        $signHits = @(Get-Hits -Name 'Sign' -Type Button)
        if ($signHits.Count -eq 0) {
            Write-CheckPass 'no command-bar button is named exactly Sign'
        } else {
            Write-CheckFail "a button named exactly Sign still exists ($($signHits.Count))"
            Write-Diagnostics 'Sign'
        }

        if ($barIndex -ge 0) {
            $line = Invoke-El -Name 'Request signature' -Type Button -Index $barIndex
            Write-Output "  $line"
            Add-Content -LiteralPath $script:Log -Value "  $line"
        }
        if (Wait-TreePattern 'Recipient email' -Seconds 10) {
            Write-CheckPass 'Request signature opens the Sign card'
        } else {
            Write-CheckFail 'the Sign card did not open'
            Write-Diagnostics 'Sign|Certificate'
        }
        Assert-El -Label 'Sign card shows the Recipient email field label' -Name 'Recipient email' -Type Text
        Assert-El -Label 'Sign card shows the Subject field label' -Name 'Subject' -Type Text
        Assert-El -Label 'Sign card shows the Message field label' -Name 'Message' -Type Text
        Assert-El -Label 'Sign card explains the PKCS#12 identity' -Name 'PKCS#12' -Regex

        # BUG-015: the card bounds its own body and pins Close, so it is asserted
        # and captured in place at 1600x1000; no window resize.
        $signWin = @(Get-Hits -Name 'Sign' -Type Window) | Select-Object -First 1
        $viewer = Get-ViewerRect
        $closeEl = Get-ChildElement -Parent $signWin -Name 'Close' -Type Button
        $signEl = Get-ChildElement -Parent $signWin -Name 'Sign' -Type Button
        $headingEl = Get-ChildElement -Parent $signWin -Name 'Certificate signature'
        $purposeEl = Get-DescendantWhere -Parent $signWin -Predicate { param($e) $e.Current.Name -like 'Choose a PKCS#12 identity*' }
        if ($null -ne $signWin -and $null -ne $closeEl -and $null -ne $signEl -and
            $null -ne $headingEl -and $null -ne $purposeEl) {
            Write-CheckPass 'Sign card has a Close button and a Sign button'
            $card = $signWin.Current.BoundingRectangle
            $heading = $headingEl.Current.BoundingRectangle
            $purpose = $purposeEl.Current.BoundingRectangle
            $closeRect = $closeEl.Current.BoundingRectangle
            $signRect = $signEl.Current.BoundingRectangle
            Write-Output "  Sign card frame: card=($([int]$card.Left),$([int]$card.Top))-($([int]$card.Right),$([int]$card.Bottom)) viewer=($($viewer.L),$($viewer.T))-($($viewer.R),$($viewer.B))"
            Add-Content -LiteralPath $script:Log -Value "Sign card frame: card=($([int]$card.Left),$([int]$card.Top))-($([int]$card.Right),$([int]$card.Bottom)) viewer=($($viewer.L),$($viewer.T))-($($viewer.R),$($viewer.B))"
            # BUG-026: the painted card frame must be inside the viewer CLIENT
            # rect with no tolerance. The old check compared the outer window
            # rect with an 8 px title-bar tolerance, which is exactly what let
            # the 150% frame (about 1067x667 pt) spill over the client.
            $client = Get-ViewerClientRect
            Write-Output "  viewer client: ($($client.L),$($client.T))-($($client.R),$($client.B)) ($($client.W)x$($client.H) px)"
            Add-Content -LiteralPath $script:Log -Value "viewer client: ($($client.L),$($client.T))-($($client.R),$($client.B)) ($($client.W)x$($client.H) px)"
            $overflow = @()
            if ($card.Top -lt $client.T) { $overflow += "top $([int]($client.T - $card.Top)) px" }
            if ($card.Bottom -gt $client.B) { $overflow += "bottom $([int]($card.Bottom - $client.B)) px" }
            if ($card.Left -lt $client.L) { $overflow += "left $([int]($client.L - $card.Left)) px" }
            if ($card.Right -gt $client.R) { $overflow += "right $([int]($card.Right - $client.R)) px" }
            if ($overflow.Count -eq 0) {
                Write-CheckPass "Sign card window frame is inside the viewer client rect with no tolerance (card=($([int]$card.Left),$([int]$card.Top))-($([int]$card.Right),$([int]$card.Bottom)) client=($($client.L),$($client.T))-($($client.R),$($client.B)); margins top=$([int]($card.Top - $client.T)) px bottom=$([int]($client.B - $card.Bottom)) px)"
            } else {
                Write-CheckFail "Sign card window frame leaves the viewer client rect: $($overflow -join ', ') (card=($([int]$card.Left),$([int]$card.Top))-($([int]$card.Right),$([int]$card.Bottom)) client=($($client.L),$($client.T))-($($client.R),$($client.B)))"
            }
            $contentTop = [int]$heading.Top
            $contentBottom = [int]([Math]::Max($purpose.Bottom, $closeRect.Bottom))
            if ($contentTop -ge $client.T + 8 -and $contentBottom -le $client.B - 8) {
                Write-CheckPass "Sign card top instruction and bottom Close are inside the viewer client with margin (content y=$contentTop..$contentBottom; margins top=$($contentTop - $client.T) px bottom=$($client.B - $contentBottom) px)"
            } else {
                Write-CheckFail "Sign card content is clipped (content y=$contentTop..$contentBottom, client $($client.T)..$($client.B))"
            }

            # Body scroll: egui's ScrollArea is not exposed with a UIA ScrollPattern
            # here, so prove the body is bounded and every control is laid out, then
            # record the scroll reachability as covered by the widget test.
            $scrollable = $null
            try {
                foreach ($el in $signWin.FindAll(
                    [System.Windows.Automation.TreeScope]::Descendants,
                    [System.Windows.Automation.Condition]::TrueCondition)) {
                    $sp = $null
                    if ($el.TryGetCurrentPattern([System.Windows.Automation.ScrollPattern]::Pattern, [ref]$sp) -and
                        $sp.Current.VerticallyScrollable) {
                        $scrollable = $sp
                        break
                    }
                }
            } catch { }
            if ($null -ne $scrollable) {
                try { $scrollable.SetScrollPercent([System.Windows.Automation.ScrollPattern]::NoScroll, 100) } catch { }
                Start-Sleep -Milliseconds 500
                $tracked = Get-DescendantWhere -Parent $signWin -Predicate { param($e) $e.Current.Name -eq 'Tracked requests' }
                if ($null -ne $tracked -and $tracked.Current.BoundingRectangle.Bottom -le $viewer.B) {
                    Write-CheckPass "Sign card body scrolls through UIA ScrollPattern and Tracked requests is reachable (bottom=$([int]$tracked.Current.BoundingRectangle.Bottom))"
                } else {
                    Write-CheckFail 'Sign card body did not scroll Tracked requests into view'
                }
                try { $scrollable.SetScrollPercent([System.Windows.Automation.ScrollPattern]::NoScroll, 0) } catch { }
            } else {
                $controls = @(
                    'Identity', 'Choose PFX...', 'Signature options', 'Reason', 'Location',
                    'Page', 'Appearance', 'Request signature', 'Recipient email', 'Subject',
                    'Message', 'Send request', 'Signature request help', 'Tracked requests'
                )
                $missing = @()
                foreach ($name in $controls) {
                    if ($null -eq (Get-DescendantWhere -Parent $signWin -Predicate { param($e) $e.Current.Name -eq $name })) {
                        $missing += $name
                    }
                }
                if ($missing.Count -eq 0) {
                    Write-CheckPass 'Sign card body is bounded and all 14 controls are laid out in the card tree'
                } else {
                    Write-CheckFail "Sign card body is missing controls: $($missing -join '; ')"
                }
                Write-CheckSkip 'BUG-015 Sign card body scroll execution: scroll_pattern_unavailable (egui ScrollArea exposes no UIA ScrollPattern; reachability covered by widget tests sign_card_scroll_reaches_every_field_and_button and request_signature_scrolls_to_and_focuses_the_recipient_field_at_150_percent)'
            }

            Take-Shot -Name 'bug-013-request-signature' -Label 'captured the Request signature card at 1600x1000 (no resize)'

            # T-0441: two-size Close/Sign measurement. The strict bounded-layout
            # proof above stays at the 1600x1000-PIXEL client (1067x667 points at
            # this host's 150% scale): frame inside the client with no tolerance,
            # body clip above the pinned footer, all 14 controls laid out. That
            # measurement is not resized and not relaxed here.
            #
            # The row assertion is measured at 1600x1000 POINTS instead
            # (2400x1500 pixels), the size the card is designed for and the size
            # the T-0438 widget harness proves the row at (`Close top - Sign
            # bottom` = +292.1 points). At 667 points tall the Sign button opens
            # below the fold, and egui reports a scrolled-out button's LAYOUT rect
            # to UI Automation, so the small-size comparison would measure the
            # opening scroll position rather than the card's row layout.
            #
            # The logical layout is a first open: egui::Window remembers the size
            # it was shown at and max_height only caps a window that grows, so
            # resizing an already-open card keeps the smaller card (measured: 608
            # points before and after a resize). The logical-size measurement
            # therefore starts a fresh viewer at 2400x1500 - the same SetWindowPos
            # a resize uses - and opens the card there for the first time. The
            # frame is re-asserted at that size before the row comparison, so the
            # larger layout is held to the same no-tolerance rule and cannot hide
            # a frame that leaves the client.
            $logicalWidth = 2400
            $logicalHeight = 1500
            $preClose = Get-SignCardGeometry
            Invoke-Element $preClose.Close 'Close (Sign card, before the logical-size session)'
            if (-not (Wait-TreeGone 'Certificate signature' -Seconds 6)) {
                Write-CheckFail 'the Sign card did not close before the logical-size session'
            } else {
                Start-CheckUi -Tag 'bug-013-logical' -Width $logicalWidth -Height $logicalHeight
                $logicalClient = Wait-ViewerClientSize -Width $logicalWidth -Height $logicalHeight
                if ($null -eq $logicalClient) {
                    Write-CheckFail "the viewer client did not reach ${logicalWidth}x${logicalHeight} px, so the logical 1600x1000 row measurement could not run"
                } elseif (-not (Open-SignCard)) {
                    Write-CheckFail 'the Sign card did not open at logical 1600x1000 (2400x1500 px)'
                    Write-Diagnostics 'Sign|Certificate'
                } else {
                    $logical = Wait-SignCardGeometry
                    if ($null -eq $logical) {
                        Write-CheckFail 'the Sign card Close and Sign buttons were not found at logical 1600x1000'
                        Write-Diagnostics 'Window "Sign"|Button "Close"|Button "Sign"'
                    } else {
                        $logicalCard = $logical.Card
                        $logicalClose = $logical.CloseRect
                        $logicalSign = $logical.SignRect
                        Write-Output "  logical 1600x1000 card: card=($([int]$logicalCard.Left),$([int]$logicalCard.Top))-($([int]$logicalCard.Right),$([int]$logicalCard.Bottom)) client=($($logicalClient.L),$($logicalClient.T))-($($logicalClient.R),$($logicalClient.B)) ($($logicalClient.W)x$($logicalClient.H) px)"
                        Add-Content -LiteralPath $script:Log -Value "logical 1600x1000 card: card=($([int]$logicalCard.Left),$([int]$logicalCard.Top))-($([int]$logicalCard.Right),$([int]$logicalCard.Bottom)) client=($($logicalClient.L),$($logicalClient.T))-($($logicalClient.R),$($logicalClient.B)) ($($logicalClient.W)x$($logicalClient.H) px)"
                        $logicalOverflow = @()
                        if ($logicalCard.Top -lt $logicalClient.T) { $logicalOverflow += "top $([int]($logicalClient.T - $logicalCard.Top)) px" }
                        if ($logicalCard.Bottom -gt $logicalClient.B) { $logicalOverflow += "bottom $([int]($logicalCard.Bottom - $logicalClient.B)) px" }
                        if ($logicalCard.Left -lt $logicalClient.L) { $logicalOverflow += "left $([int]($logicalClient.L - $logicalCard.Left)) px" }
                        if ($logicalCard.Right -gt $logicalClient.R) { $logicalOverflow += "right $([int]($logicalCard.Right - $logicalClient.R)) px" }
                        if ($logicalOverflow.Count -eq 0) {
                            Write-CheckPass "Sign card window frame is inside the viewer client rect with no tolerance at logical 1600x1000 (2400x1500 px) (card=($([int]$logicalCard.Left),$([int]$logicalCard.Top))-($([int]$logicalCard.Right),$([int]$logicalCard.Bottom)) client=($($logicalClient.L),$($logicalClient.T))-($($logicalClient.R),$($logicalClient.B)); margins top=$([int]($logicalCard.Top - $logicalClient.T)) px bottom=$([int]($logicalClient.B - $logicalCard.Bottom)) px)"
                        } else {
                            Write-CheckFail "Sign card window frame leaves the viewer client rect at logical 1600x1000: $($logicalOverflow -join ', ') (card=($([int]$logicalCard.Left),$([int]$logicalCard.Top))-($([int]$logicalCard.Right),$([int]$logicalCard.Bottom)) client=($($logicalClient.L),$($logicalClient.T))-($($logicalClient.R),$($logicalClient.B)))"
                        }
                        if ($logicalClose.Top -ge $logicalSign.Bottom) {
                            Write-CheckPass "Sign card Close is below the Sign button, not in its row at logical 1600x1000 (close top=$([int]$logicalClose.Top) >= sign bottom=$([int]$logicalSign.Bottom); clearance $([int]($logicalClose.Top - $logicalSign.Bottom)) px)"
                        } else {
                            Write-CheckFail "Sign card Close shares the Sign row at logical 1600x1000 (close top=$([int]$logicalClose.Top) < sign bottom=$([int]$logicalSign.Bottom))"
                        }
                        Take-Shot -Name 'bug-013-request-signature-logical' -Label 'captured the Request signature card at logical 1600x1000 (2400x1500 px at 150%)'
                        Invoke-Element $logical.Close 'Close (Sign card)'
                        if (Wait-TreeGone 'Certificate signature' -Seconds 6) {
                            Write-CheckPass 'Sign card closes from its Close button'
                        } else {
                            Write-CheckFail 'the Sign card did not close'
                        }
                    }
                }
            }

        } else {
            Write-CheckFail "Sign card controls not found (window=$($null -ne $signWin) heading=$($null -ne $headingEl) purpose=$($null -ne $purposeEl) close=$($null -ne $closeEl) sign=$($null -ne $signEl))"
            Write-Diagnostics 'Window "Sign"|Certificate signature|Button "Close"|Button "Sign"'
        }
    } catch {
        Write-CheckFail "BUG-013 group: $($_.Exception.Message)"
    } finally {
        Close-SmokeUi -Tag 'bug-011/013'
    }

    # --- BUG-014 and BUG-012 ----------------------------------------------
    try {
        Start-CheckUi -Tag 'bug-014/012'
        if (Invoke-ElChecked -Message 'Help opens from the title bar' -Name 'Help' -Type Button) {
            Assert-HelpTopics 'Help lists all six task topics'
            Assert-HelpTopicsVisible 'Help task topics are inside the visible window on open at 1600x1000'
            Take-Shot -Name 'bug-014-help-topics' -Label 'captured the Help window with its task topics on open (no scrolling or resizing)'
            Write-CheckSkip 'BUG-014 F1 opens Help: keyboard_input_unavailable (covered by ui.rs widget test f1_opens_the_help_window and the Help click gate tests a_click_inside_the_help_window_does_not_start_a_comment_behind_it and a_click_inside_the_help_window_does_not_place_a_signature_behind_it)'
            if (Close-EguiWindow -Title 'PDFXI help') {
                if (Wait-TreeGone 'Task: edit text' -Seconds 8) {
                    Write-CheckPass 'Help closes from its window close button'
                } else {
                    Write-CheckFail 'Help did not close'
                }
            } else {
                Write-CheckFail 'could not close the Help window through UI Automation'
                Write-Diagnostics 'Close window|PDFXI help'
            }
        } else {
            Write-CheckFail 'title-bar Help control could not be invoked'
        }

        # BUG-014: the in-card help control still opens the request task topic.
        # The title-bar Help capture above is taken on first open; this deep link
        # only checks the second entry point.
        $barIdx = Get-CommandBarIndex -Name 'Request signature'
        if ($barIdx -ge 0) {
            $line = Invoke-El -Name 'Request signature' -Type Button -Index $barIdx
            Write-Output "  $line"
            Add-Content -LiteralPath $script:Log -Value "  $line"
            if (Wait-TreePattern 'Signature request help' -Seconds 10) {
                $line = Invoke-El -Name 'Signature request help' -Type Button -Index 0
                Write-Output "  $line"
                Add-Content -LiteralPath $script:Log -Value "  $line"
                if (Wait-TreePattern 'Open Request signature, fill Recipient email' -Seconds 10) {
                    Write-CheckPass 'the Request signature help opens the request task topic'
                } else {
                    Write-CheckFail 'the Request signature help did not show the request task topic'
                    Write-Diagnostics 'Task:|request'
                }
                $signWin2 = @(Get-Hits -Name 'Sign' -Type Window) | Select-Object -First 1
                $signClose2 = Get-ChildElement -Parent $signWin2 -Name 'Close' -Type Button
                if ($null -ne $signClose2) {
                    Invoke-Element $signClose2 "Close (Sign card)"
                    if (-not (Wait-TreeGone 'Certificate signature' -Seconds 8)) {
                        Write-CheckFail 'the Sign card did not close after the request help'
                    }
                } else {
                    Write-CheckFail 'the Sign card Close button was not found after the request help'
                }
                if (Close-EguiWindow -Title 'PDFXI help') {
                    if (-not (Wait-TreeGone 'Task: edit text' -Seconds 8)) {
                        Write-CheckFail 'the request-topic Help window did not close'
                    }
                } else {
                    Write-CheckFail 'could not close the request-topic Help window'
                }
            } else {
                Write-CheckFail 'the Sign card has no Signature request help control'
                Write-Diagnostics 'Signature request help|Recipient email'
            }
        } else {
            Write-CheckFail 'the command-bar Request signature button was not found for the help deep link'
        }

        # Place signature -> Signature placement help. The tools panel is a
        # toggle, so only open it when it is not already open.
        if (-not @(Get-Hits -Name 'Search tools' -Type Edit).Count) {
            Invoke-ElChecked -Message 'Tools opens the tools panel' -Name 'Tools' -Type Button | Out-Null
        }
        if (Wait-TreePattern '^Button "Place signature"' -Seconds 8) {
            Write-CheckPass 'tools panel lists Place signature'
        } else {
            Write-CheckFail 'tools panel did not list Place signature'
            Write-Diagnostics 'Place signature|Tools'
        }
        $line = Invoke-El -Name 'Place signature' -Type Button -Index 0
        Write-Output "  $line"
        Add-Content -LiteralPath $script:Log -Value "  $line"
        if (Wait-TreePattern 'Signature placement help' -Seconds 8) {
            Write-CheckPass 'Place signature card has a Signature placement help control'
            $line = Invoke-El -Name 'Signature placement help' -Type Button -Index 0
            Write-Output "  $line"
            Add-Content -LiteralPath $script:Log -Value "  $line"
            if (Wait-TreePattern 'ghost rectangle shows where the signature will land' -Seconds 10) {
                Write-CheckPass 'dialog Help opens the placement task text'
            } else {
                Write-CheckFail 'dialog Help did not show the placement task text'
                Write-Diagnostics 'signature|ghost|Task:'
            }
            Take-Shot -Name 'bug-014-dialog-help' -Label 'captured Help opened from the Place signature card'
            if (Close-EguiWindow -Title 'PDFXI help') {
                if (-not (Wait-TreeGone 'Task: edit text' -Seconds 8)) {
                    Write-CheckFail 'dialog Help window did not close'
                }
            } else {
                Write-CheckFail 'could not close the dialog Help window'
                Write-Diagnostics 'Close window|PDFXI help'
            }
        } else {
            Write-CheckFail 'Place signature card has no Signature placement help control'
            Write-Diagnostics 'Place signature|help'
        }

        # BUG-012: the three placement modes and their actions. The card shows
        # one mode at a time, so each mode is selected through UI Automation and
        # its placement button asserted.
        if (Wait-TreePattern 'Place typed signature' -Seconds 6) {
            Write-CheckPass 'Place signature shows Place typed signature'
        } else {
            Write-CheckFail 'Place signature does not show Place typed signature'
            Write-Diagnostics 'signature'
        }
        Take-Shot -Name 'bug-012-place-signature' -Label 'captured the Place signature card'
        foreach ($case in @(
            @{ Mode = 'Draw'; Action = 'Place drawn signature' },
            @{ Mode = 'Image'; Action = 'Place image signature' }
        )) {
            if (Invoke-ElChecked -Message "Place signature selects the $($case.Mode) mode" -Name $case.Mode -Type Button) {
                if (Wait-TreePattern ([regex]::Escape($case.Action)) -Seconds 6) {
                    Write-CheckPass "Place signature shows $($case.Action) in $($case.Mode) mode"
                } else {
                    Write-CheckFail "Place signature does not show $($case.Action) in $($case.Mode) mode"
                    Write-Diagnostics 'signature'
                }
            }
        }
        Invoke-El -Name 'Type' -Type Button -Index 0 | Out-Null
        Write-CheckSkip 'BUG-012 hover preview and click placement: pointer_input_unavailable (covered by signature_place.rs tests signature_preview_rect_clamps_at_all_four_edges, typed_and_drawn_click_placement_uses_the_pointer_rect_not_the_default, typed_click_placement_can_be_hit_tested_dragged_and_reopened, a_canvas_click_maps_through_the_crop_box_on_an_intrinsic_rotate_90_page, and the crop/rotation mapping tests page_mapping_uses_the_inset_crop_box_origin, page_mapping_unrotates_the_intrinsic_page_rotation and shell_pointer_on_a_cropped_rotated_page_uses_the_crop_origin)'
    } catch {
        Write-CheckFail "BUG-014/012 group: $($_.Exception.Message)"
    } finally {
        Close-SmokeUi -Tag 'bug-014/012'
    }

    # --- BUG-010 ----------------------------------------------------------
    try {
        Start-CheckUi -Tag 'bug-010'
        Take-Shot -Name 'bug-010-before' -Label 'captured the document before Edit text'
        if (Invoke-ElChecked -Message 'Edit opens the Edit PDF card' -Name 'Edit' -Type Button) {
            if (Wait-TreePattern 'Edit text' -Seconds 8) {
                Write-CheckPass 'Edit PDF card offers Edit text'
                $line = Invoke-El -Name 'Edit text' -Type Button -Index 0
                Write-Output "  $line"
                Add-Content -LiteralPath $script:Log -Value "  $line"
            } else {
                Write-CheckFail 'Edit PDF card did not offer Edit text'
                Write-Diagnostics 'Edit'
            }
        }
        $status = Get-EditStatusText -Seconds 8
        if ($status) {
            Write-Output "  status: $status"
            Add-Content -LiteralPath $script:Log -Value "  status: $status"
            if ($status -match '(?i)click|select' -and $status -notmatch '(?i)OCR') {
                Write-CheckPass "entering Edit text sets an instruction status, not an OCR job: '$status'"
            } else {
                Write-CheckFail "Edit text status is not a click/select instruction: '$status'"
            }
        } else {
            Write-CheckFail 'could not read a status line after Edit text'
            Write-Diagnostics 'status|Edit PDF'
        }
        Assert-NoOcrJob -Label 'no OCR job status appears after entering Edit text'
        Assert-NoDirtyMarker -DocumentName 'annotated.pdf' -Label 'the window and tab show no unsaved-change marker'
        Take-Shot -Name 'bug-010-after' -Label 'captured the document after Edit text'
    } catch {
        Write-CheckFail "BUG-010 group: $($_.Exception.Message)"
    } finally {
        Close-SmokeUi -Tag 'bug-010'
    }

    # --- BUG-027: version-specific BUG-010 fixtures ------------------------
    $bug010Vector = $script:Bug010['vector-highlight']
    $bug010Form = $script:Bug010['form-xobject']
    try {
        Invoke-Bug010FixtureCheck -Kind 'vector-highlight' `
            -Path $bug010Vector `
            -ExpectedStatusPattern '^This page has (text or vector )?content that OCR would replace' `
            -ExpectedStatusLabel 'the vector-highlight page reports content OCR would replace'
    } catch {
        Write-CheckFail "BUG-027 vector-highlight group: $($_.Exception.Message)"
    } finally {
        Close-SmokeUi -Tag 'bug-010-vector'
    }
    try {
        Invoke-Bug010FixtureCheck -Kind 'form-xobject' `
            -Path $bug010Form `
            -ExpectedStatusPattern '^Edit PDF: ' `
            -ExpectedStatusLabel 'the Form XObject page is a text page, so no OCR runs'
    } catch {
        Write-CheckFail "BUG-027 form-xobject group: $($_.Exception.Message)"
    } finally {
        Close-SmokeUi -Tag 'bug-010-form'
    }

    # --- the viewer must not have saved the fixture -----------------------
    $annotateAfter = Invoke-CliText -Arguments @('annotate', 'list', $pdf)
    Add-Content -LiteralPath $script:Log -Value "annotate list (after):`n$($annotateAfter.Text)"
    if ($annotateAfter.ExitCode -eq $annotateBefore.ExitCode -and
        (($annotateAfter.Text -replace "`r`n", "`n") -eq ($annotateBefore.Text -replace "`r`n", "`n"))) {
        Write-CheckPass 'the annotation set is unchanged: entering Edit text did not save the document'
    } else {
        Write-CheckFail "the annotation set changed:`n$($annotateAfter.Text)"
    }
    $afterHash = (Get-FileHash -LiteralPath $pdf -Algorithm SHA256).Hash
    if ($afterHash -eq $expectedHash) {
        Write-CheckPass 'the fixture bytes are unchanged after the viewer sessions'
    } else {
        Write-CheckFail "the fixture bytes changed: $afterHash"
    }
} finally {
    Stop-Ui -Force -WaitMs 1500 | Out-Null
    Start-Sleep -Milliseconds 400
    if (@(Get-UiProc).Count) {
        Write-CheckFail 'the viewer is still running after the final WM_CLOSE'
        @(Get-UiProc) | Stop-Process -Force -ErrorAction SilentlyContinue
    }
    # Keep the evidence directory clean: the harness's redirected stdout and
    # stderr and the CLI capture files are diagnostics, not evidence.
    foreach ($stray in @(
        (Join-Path $OutDir 'ui-stdout.txt'),
        (Join-Path $OutDir 'ui-stderr.txt'),
        (Join-Path $OutDir 'cli-stdout.txt'),
        (Join-Path $OutDir 'cli-stderr.txt'),
        (Join-Path $PSScriptRoot 'ui-stdout.txt'),
        (Join-Path $PSScriptRoot 'ui-stderr.txt')
    )) {
        Remove-Item -LiteralPath $stray -Force -ErrorAction SilentlyContinue
    }
}

if ($script:Failures -gt 0) {
    Write-Output "INSTALLED 0.1.11 CHECK FAILED: passes=$($script:Passes) failures=$($script:Failures) skips=$($script:Skips)"
    Write-Output "log: $($script:Log)"
    exit 1
}
Write-Output "INSTALLED 0.1.11 CHECK PASSED: passes=$($script:Passes) failures=0 skips=$($script:Skips)"
Write-Output "log: $($script:Log)"
exit 0
