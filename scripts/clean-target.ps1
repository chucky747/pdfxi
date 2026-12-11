<#
.SYNOPSIS
    Removes stale Cargo build caches from a PDFXI checkout and keeps the newest
    verified build directory.

.DESCRIPTION
    Cargo target directories grow to hundreds of gigabytes because every lane
    builds into its own directory (target/lanes/<lane>) and nothing removes them.
    This script deletes only regenerable build caches and leaves what a reviewer
    or a user still needs:

    * target/<KeepTarget> (default integration), the newest verified build;
    * target/tools (downloaded tooling) and target/package (release files);
    * target/release-gates and target/verify;
    * every *-out folder inside a lane (fixed-path test output cited in evidence)
      and every *.log at any level;
    * the logs and scratch files at the root of target/.

    It refuses to run outside a repository root, while cargo/rustc runs, or when
    target/ itself is a junction. A junction is unlinked as a link and never
    recursed into, unless -FollowJunctionTargets is given.

.PARAMETER Root
    Repository root. Defaults to the parent of this script's folder.

.PARAMETER KeepTarget
    Names under target/ to keep. Defaults to integration.

.PARAMETER FollowJunctionTargets
    Also delete the folder a junction points at. Off by default because the
    target can be outside the repository.

.PARAMETER DryRun
    List what would be deleted and delete nothing.

.EXAMPLE
    ./scripts/clean-target.ps1 -DryRun

.EXAMPLE
    ./scripts/clean-target.ps1 -KeepTarget integration,my-release
#>
[CmdletBinding()]
param(
    [string] $Root = (Split-Path -Parent $PSScriptRoot),
    [string[]] $KeepTarget = @('integration'),
    [switch] $FollowJunctionTargets,
    [switch] $DryRun
)

$ErrorActionPreference = 'Stop'

$rootPath = (Resolve-Path -LiteralPath $Root).Path
if (-not (Test-Path -LiteralPath (Join-Path $rootPath 'Cargo.toml'))) {
    throw "not a repository root (no Cargo.toml): $rootPath"
}
if (Get-Process cargo, rustc -ErrorAction SilentlyContinue) {
    throw 'cargo or rustc is running; wait for it to finish'
}

$targetRoot = Join-Path $rootPath 'target'
if (-not (Test-Path -LiteralPath $targetRoot)) {
    throw "no target directory under $rootPath"
}
if ((Get-Item -LiteralPath $targetRoot).Attributes -band [IO.FileAttributes]::ReparsePoint) {
    throw "target itself is a junction or symlink; clean the folder it points at instead: $targetRoot"
}

$driveName = $null
try { $driveName = (Get-Item -LiteralPath $targetRoot).PSDrive.Name } catch { $driveName = $null }

function Get-FreeSpace {
    if ($null -eq $driveName) { return $null }
    $d = Get-PSDrive -Name $driveName -ErrorAction SilentlyContinue
    if ($null -eq $d) { return $null } else { return $d.Free }
}

function Get-ByteSize([string] $Path) {
    $sum = (Get-ChildItem -LiteralPath $Path -Recurse -Force -File -ErrorAction SilentlyContinue |
        Measure-Object Length -Sum).Sum
    if ($null -eq $sum) { 0 } else { $sum }
}

function Unlink-Junction([string] $Path) {
    if ($DryRun) {
        'would unlink junction {0}' -f $Path
        return
    }
    [IO.Directory]::Delete($Path, $false)
    'unlinked junction {0}' -f $Path
}

function Remove-Tree([string] $Path) {
    $size = Get-ByteSize $Path
    if ($DryRun) {
        'would delete {0,10:N2} GB  {1}' -f ($size / 1GB), $Path
        return
    }
    # rd is much faster than Remove-Item on six-figure file counts.
    cmd /c rd /s /q "`"$Path`"" 2>$null | Out-Null
    if (Test-Path -LiteralPath $Path) {
        throw "could not remove $Path"
    }
    'deleted      {0,10:N2} GB  {1}' -f ($size / 1GB), $Path
}

$freeBefore = Get-FreeSpace
'size before: {0:N2} GB' -f ((Get-ByteSize $targetRoot) / 1GB)
if ($null -ne $freeBefore) { 'free before: {0:N2} GB' -f ($freeBefore / 1GB) }

# 0. Never delete the newest build by accident: say which folder is kept and
#    whether it really holds a PDFXI binary.
foreach ($keep in $KeepTarget) {
    $keepPath = Join-Path $targetRoot $keep
    if (-not (Test-Path -LiteralPath $keepPath -PathType Container)) {
        'warning: keep target ''{0}'' does not exist under {1}' -f $keep, $targetRoot
        continue
    }
    $binary = Get-ChildItem -LiteralPath $keepPath -Recurse -Depth 3 -File -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -in 'pdfxi.exe', 'pdfxi-ui.exe' } |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if ($null -eq $binary) {
        'warning: keep target ''{0}'' has no pdfxi.exe or pdfxi-ui.exe; pass -KeepTarget with the newest build folder' -f $keep
    } else {
        'keeping {0} ({1:N2} GB), newest binary {2} at {3:yyyy-MM-dd HH:mm}' -f $keep,
            ((Get-ByteSize $keepPath) / 1GB), $binary.Name, $binary.LastWriteTime
    }
}

# 1. Lane junctions: remove the link, never recurse into it.
$laneRoot = Join-Path $targetRoot 'lanes'
$lanes = @()
if (Test-Path -LiteralPath $laneRoot) {
    foreach ($item in Get-ChildItem -LiteralPath $laneRoot -Directory -Force) {
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) {
            Unlink-Junction $item.FullName
            if ($FollowJunctionTargets) {
                foreach ($t in $item.Target) {
                    if ($t -and (Test-Path -LiteralPath $t -PathType Container)) { Remove-Tree $t }
                }
            }
        } else {
            $lanes += $item
        }
    }
}

# 2. Build caches inside lanes. Everything else in a lane stays.
foreach ($lane in $lanes) {
    foreach ($cache in 'debug', 'doc', 'tmp', 'release') {
        $path = Join-Path $lane.FullName $cache
        if (Test-Path -LiteralPath $path -PathType Container) { Remove-Tree $path }
    }
}

# 3. Stale top-level target directories, except the ones we keep. A top-level
#    junction is unlinked too, because a build that lives elsewhere is exactly
#    the lingering build this script exists to remove.
$keepDirs = @($KeepTarget) + @('lanes', 'tools', 'package', 'release-gates', 'verify')
foreach ($dir in Get-ChildItem -LiteralPath $targetRoot -Directory -Force) {
    if ($keepDirs -contains $dir.Name) { continue }
    if ($dir.Name -like '*-out') { continue }
    if ($dir.Attributes -band [IO.FileAttributes]::ReparsePoint) {
        Unlink-Junction $dir.FullName
        if ($FollowJunctionTargets) {
            foreach ($t in $dir.Target) {
                if ($t -and (Test-Path -LiteralPath $t -PathType Container)) { Remove-Tree $t }
            }
        }
        continue
    }
    Remove-Tree $dir.FullName
}

# 4. Logs, scratch files and diffs at the root of target/ are evidence; they stay.

$freeAfter = Get-FreeSpace
'size after:  {0:N2} GB' -f ((Get-ByteSize $targetRoot) / 1GB)
if ($null -ne $freeAfter) { 'free after:  {0:N2} GB' -f ($freeAfter / 1GB) }