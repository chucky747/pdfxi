# Installed-build checks for the five 0.1.11 fixes (T-0419).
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
#
# It prints one PASS/FAIL/SKIP line per assertion, then a summary. The exit code
# is non-zero only when an assertion FAILs (skips alone still exit 0), which is
# what this host can prove.
#
# The Sign card is about 1007 UI points tall. At 1.5x DPI that is taller than the
# 1000 px window, so the script grows the window to the card height before the
# BUG-013 capture; PrintWindow then records the whole card, and the Close row is
# reachable through UI Automation even when it is below the physical screen.
#
# Usage:
#   powershell -NoProfile -File scripts/installed-0.1.11-check.ps1
#   powershell -NoProfile -File scripts/installed-0.1.11-check.ps1 `
#     -Exe "$env:LOCALAPPDATA\Programs\PDFXI\pdfxi-ui.exe" -OutDir docs/evidence/release/T-0415

[CmdletBinding()]
param(
    [string]$Exe = '',
    [string]$Cli = '',
    [string]$FixtureDir = '',
    [string]$OutDir = '',
    [int]$WaitMs = 3500
)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
if (-not $Exe) { $Exe = Join-Path $env:LOCALAPPDATA 'Programs\PDFXI\pdfxi-ui.exe' }
if (-not $Cli) { $Cli = Join-Path (Split-Path $Exe -Parent) 'pdfxi.exe' }
if (-not $FixtureDir) { $FixtureDir = Join-Path $root 'docs\evidence\release\T-0415\fixtures' }
if (-not $OutDir) { $OutDir = Join-Path $root 'docs\evidence\release\T-0415' }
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
        return $false
    }
    $line = Invoke-El -Name $Name -Regex:$Regex -Type $Type -Index $Index
    Write-Output "  $line"
    Add-Content -LiteralPath $script:Log -Value "  $line"
    if ($line -match 'via=none') {
        Write-CheckFail "$Message (no Invoke/Toggle/SelectionItem pattern)"
        return $false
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

function Expand-WindowFor {
    # Grow the native window to the card height so PrintWindow records the whole
    # floating card. The card is anchored to the window centre, so a taller
    # window gives it margin above and below. Returns the new window rect.
    param([IntPtr]$Hwnd, [string]$Title)
    $card = @(Get-Hits -Name $Title -Type Window) | Select-Object -First 1
    if ($null -eq $card) { return }
    $wr = New-Object RvW+RECT
    [void][RvW]::GetWindowRect($Hwnd, [ref]$wr)
    $height = $wr.B - $wr.T
    $width = $wr.R - $wr.L
    $cardRect = $card.Current.BoundingRectangle
    $need = [int]$cardRect.Height + 180
    if ($need -gt $height) {
        [void][RvW]::SetWindowPos($Hwnd, [IntPtr]::Zero, 0, 0, $width, $need, 0x16)
        Start-Sleep -Milliseconds 1000
        $line = "RESIZE window ${width}x${need} to fit the ${Title} card"
        Write-Output "  $line"
        Add-Content -LiteralPath $script:Log -Value $line
    }
    return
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
        return $true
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
    param([string]$Tag)
    Stop-Ui -Force -WaitMs 1500 | Out-Null
    Start-Sleep -Milliseconds 400
    $pdf = Join-Path $FixtureDir 'annotated.pdf'
    $line = Start-Ui -ArgList @("`"$pdf`"") -WaitMs $WaitMs -Width 1600 -Height 1000
    Write-Output "  $line"
    Add-Content -LiteralPath $script:Log -Value $line
    if (-not @(Get-UiProc).Count) { throw "viewer did not stay alive for $Tag" }
    if (-not (Wait-TreePattern 'annotated\.pdf' -Seconds 15)) {
        throw "annotated.pdf did not appear in the viewer for $Tag"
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

# --- preconditions ---------------------------------------------------------

$pdf = Join-Path $FixtureDir 'annotated.pdf'
if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) { throw "viewer not found: $Exe" }
if (-not (Test-Path -LiteralPath $Cli -PathType Leaf)) { throw "CLI not found: $Cli" }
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
. (Join-Path $PSScriptRoot 'ui-harness.ps1')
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
        Write-CheckSkip 'BUG-011 note select, drag and Delete: pointer_input_unavailable (covered by comments.rs widget tests hit_test_selects_the_topmost_note_at_its_rect, dragging_a_note_persists_the_new_position_after_reopen, delete_removes_only_the_selected_note, overlay_labels_stay_short_for_short_and_long_notes)'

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

        # The card is taller than the window at this DPI; grow the window so the
        # capture and the bottom Close row are both real, then capture.
        Expand-WindowFor -Hwnd $win -Title 'Sign'
        Take-Shot -Name 'bug-013-request-signature' -Label 'captured the Request signature card'

        $signWin = @(Get-Hits -Name 'Sign' -Type Window) | Select-Object -First 1
        $closeEl = Get-ChildElement -Parent $signWin -Name 'Close' -Type Button
        $signEl = Get-ChildElement -Parent $signWin -Name 'Sign' -Type Button
        if ($null -ne $closeEl -and $null -ne $signEl) {
            Write-CheckPass 'Sign card has a Close button and a Sign button'
            $closeRect = $closeEl.Current.BoundingRectangle
            $signRect = $signEl.Current.BoundingRectangle
            if ($closeRect.Top -ge $signRect.Bottom) {
                Write-CheckPass "Sign card Close is below the Sign button, not in its row (close top=$([int]$closeRect.Top) >= sign bottom=$([int]$signRect.Bottom))"
            } else {
                Write-CheckFail "Sign card Close shares the Sign row (close top=$([int]$closeRect.Top) < sign bottom=$([int]$signRect.Bottom))"
            }
            Invoke-Element $closeEl "Close (Sign card)"
            if (Wait-TreeGone 'Certificate signature' -Seconds 6) {
                Write-CheckPass 'Sign card closes from its Close button'
            } else {
                Write-CheckFail 'the Sign card did not close'
            }
        } else {
            Write-CheckFail "Sign card Close/Sign controls not found (close=$($null -ne $closeEl) sign=$($null -ne $signEl))"
            Write-Diagnostics 'Window "Sign"|Button "Close"|Button "Sign"'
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
            Write-CheckSkip 'BUG-014 F1 opens Help: keyboard_input_unavailable (covered by ui.rs widget test f1_opens_the_help_window)'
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

        # The Help window opens with the task list just below its scroll
        # viewport at 125% DPI, and this host cannot send a wheel event. The
        # app's own Request signature help scrolls the list into view; the
        # scroll position survives closing and reopening the window, so the
        # reopened title-bar Help captures all six topics at once. This is the
        # app's own affordance (open_help_topic), driven through UI Automation.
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
                $signWin = @(Get-Hits -Name 'Sign' -Type Window) | Select-Object -First 1
                $signClose = Get-ChildElement -Parent $signWin -Name 'Close' -Type Button
                if ($null -ne $signClose) {
                    Invoke-Element $signClose "Close (Sign card)"
                    if (-not (Wait-TreeGone 'Certificate signature' -Seconds 8)) {
                        Write-CheckFail 'the Sign card did not close after the request help'
                    }
                } else {
                    Write-CheckFail 'the Sign card Close button was not found after the request help'
                }
                if (Close-EguiWindow -Title 'PDFXI help') {
                    if (-not (Wait-TreeGone 'Task: edit text' -Seconds 8)) {
                        Write-CheckFail 'the scrolled Help window did not close'
                    }
                } else {
                    Write-CheckFail 'could not close the scrolled Help window'
                }
                if (Invoke-ElChecked -Message 'Help reopens from the title bar' -Name 'Help' -Type Button) {
                    # help_topic is cleared on close, but egui keeps the
                    # collapsible header's own open state. If the request body
                    # is still expanded it pushes the last topics past the
                    # viewport, so collapse it through UI Automation first.
                    $reqEl = @(Get-Hits -Name 'Task: request a signature' -Type Button) | Select-Object -First 1
                    $fillEl = @(Get-Hits -Name 'Task: fill a form' -Type Button) | Select-Object -First 1
                    if ($null -ne $reqEl -and $null -ne $fillEl) {
                        $gap = $fillEl.Current.BoundingRectangle.Top - $reqEl.Current.BoundingRectangle.Top
                        if ($gap -gt 100) {
                            Invoke-Element $reqEl 'collapse Task: request a signature'
                            Start-Sleep -Milliseconds 700
                        }
                    }
                    Assert-HelpTopics 'reopened Help shows all six task topics'
                    Take-Shot -Name 'bug-014-help-topics' -Label 'captured the Help window with its task topics'
                    if (Close-EguiWindow -Title 'PDFXI help') {
                        if (-not (Wait-TreeGone 'Task: edit text' -Seconds 8)) {
                            Write-CheckFail 'the topics Help window did not close'
                        }
                    } else {
                        Write-CheckFail 'could not close the topics Help window'
                    }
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
        Write-CheckSkip 'BUG-012 hover preview and click placement: pointer_input_unavailable (covered by signature_place.rs widget tests signature_preview_rect_clamps_at_all_four_edges, typed_and_drawn_click_placement_uses_the_pointer_rect_not_the_default, typed_click_placement_can_be_hit_tested_dragged_and_reopened)'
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
        $status = $null
        $deadline = (Get-Date).AddSeconds(8)
        while ((Get-Date) -lt $deadline -and -not $status) {
            $statusHits = @(Get-Hits -Name '^Edit PDF: ' -Regex -Type Text)
            if ($statusHits.Count -gt 0) { $status = $statusHits[0].Current.Name; break }
            $ocrHits = @(Get-Hits -Name '^OCR page [0-9]+:' -Regex -Type Text)
            if ($ocrHits.Count -gt 0) { $status = $ocrHits[0].Current.Name; break }
            Start-Sleep -Milliseconds 300
        }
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
        $ocr = @(Tree -Match 'Text "OCR page [0-9]+:' | Where-Object { $_ -notmatch '^TREE nodes=' })
        if ($ocr.Count -eq 0) {
            Write-CheckPass 'no OCR job status appears after entering Edit text'
        } else {
            Write-CheckFail "an OCR job status appeared: $($ocr[0])"
        }
        $title = [RvW]::Title((Get-UiWin))
        Write-Output "  window title: '$title'"
        Add-Content -LiteralPath $script:Log -Value "  window title: '$title'"
        $dirtyTab = @(Get-Hits -Name 'annotated\.pdf \*$' -Regex)
        if ($title -notmatch '\*|\u2022' -and $dirtyTab.Count -eq 0) {
            Write-CheckPass 'the window and tab show no unsaved-change marker'
        } else {
            Write-CheckFail "an unsaved-change marker is showing (title '$title', dirty tabs $($dirtyTab.Count))"
        }
        Take-Shot -Name 'bug-010-after' -Label 'captured the document after Edit text'
    } catch {
        Write-CheckFail "BUG-010 group: $($_.Exception.Message)"
    } finally {
        Close-SmokeUi -Tag 'bug-010'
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