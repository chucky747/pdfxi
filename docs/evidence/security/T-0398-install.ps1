<#
.SYNOPSIS
  T-0398: install the audited `design-taste-frontend` skill into an OpenCode
  skills directory, from the staged audit tree only.

.DESCRIPTION
  This script is the reviewed install step for TASK-002. It is deliberately
  manual and inert with respect to the downloaded repository:

    * Source and Target are explicit mandatory parameters.
    * Only allowlisted relative paths under the staged tree are copied.
    * Every copied file's SHA-256 is checked against the audited manifest
      `t0398-file-hashes.csv` both before and after the copy.
    * The five pre-existing skills are expected to exist. They are snapshotted
      as (relative path, SHA-256) before copying and re-verified afterwards;
      the install fails if any of them changed or disappeared. It refuses only
      if the destination design-taste-frontend already exists.
    * It never executes install.sh, gate.mjs, or any other downloaded file;
      it uses only Copy-Item, Get-FileHash and filesystem inspection.
    * Use -DryRun to print the hash manifest and perform all checks without
      writing anything.

  The source, hashes, findings and removal instructions are recorded in
  docs/evidence/security/T-0398.md.

.PARAMETER Source
  Full path of the staged tree, e.g.
  <repo>\target\tmp\taste-skill-audit\<sha>\staged\design-taste-frontend

.PARAMETER Target
  Full path of the OpenCode skills directory, e.g.
  <home>\.config\opencode\skills

.PARAMETER Manifest
  Per-file audit manifest CSV. Defaults to t0398-file-hashes.csv next to this
  script.

.PARAMETER DryRun
  Validate and print the hash manifest without copying any file.

.EXAMPLE
  .\T-0398-install.ps1 -Source '<staged>\design-taste-frontend' -Target '<skills-root>' -DryRun
  .\T-0398-install.ps1 -Source '<staged>\design-taste-frontend' -Target '<skills-root>'
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)] [string] $Source,
    [Parameter(Mandatory = $true)] [string] $Target,
    [string] $Manifest = '',
    [switch] $DryRun
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# $PSScriptRoot is empty during parameter binding under `powershell -File`, so
# the default manifest path must be resolved after binding. An explicit
# -Manifest is used exactly as supplied.
if ([string]::IsNullOrWhiteSpace($Manifest)) {
    $scriptDir = $PSScriptRoot
    if ([string]::IsNullOrWhiteSpace($scriptDir)) {
        $scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
    }
    $Manifest = Join-Path $scriptDir 't0398-file-hashes.csv'
}

$InstallName = 'design-taste-frontend'
$ExpectedFileCount = 1632
$Protected = @(
    'agent-testing',
    'inter-session-communication',
    'memory',
    'opencode-visual-design-concepts',
    'pdf'
)
# Only these relative path prefixes may be installed. Everything else in the
# downloaded repository (install.sh, plugin manifests, tests, examples, root
# assets, CI workflow) is deliberately excluded.
$AllowedPrefix = '^(?:SKILL\.md|LICENSE|assets/|library/|references/|scripts/)'
$AllowedExt = @('.svg', '.js', '.json', '.html', '.css', '.webp', '.png', '.jpg', '.md', '.mjs', '')

function Fail([string] $Message) {
    throw "T-0398 install refused: $Message"
}

# ---------------------------------------------------------------- inputs
$src = [System.IO.Path]::GetFullPath($Source)
$dstRoot = [System.IO.Path]::GetFullPath($Target)
$manifestPath = [System.IO.Path]::GetFullPath($Manifest)

if (-not (Test-Path -LiteralPath $src -PathType Container)) { Fail "Source directory not found: $src" }
if (-not (Test-Path -LiteralPath $dstRoot -PathType Container)) { Fail "Target skills directory not found: $dstRoot" }
if (-not (Test-Path -LiteralPath $manifestPath -PathType Leaf)) { Fail "Audit manifest not found: $manifestPath" }
foreach ($required in @('SKILL.md', 'LICENSE', 'scripts/gate.mjs')) {
    if (-not (Test-Path -LiteralPath (Join-Path $src ($required -replace '/', [System.IO.Path]::DirectorySeparatorChar)) -PathType Leaf)) {
        Fail "Staged tree is missing $required"
    }
}

# ---------------------------------------------------------------- protected skills
# The five existing skills are expected to be present. Existence is never a
# refusal condition; any change to their files is.
function Get-SkillSnapshot([string] $root) {
    if (-not (Test-Path -LiteralPath $root -PathType Container)) { return '<MISSING>' }
    $entries = @()
    foreach ($f in @(Get-ChildItem -LiteralPath $root -Recurse -File -Force)) {
        $rel = $f.FullName.Substring($root.Length).TrimStart([System.IO.Path]::DirectorySeparatorChar).Replace([System.IO.Path]::DirectorySeparatorChar, '/')
        $sha = (Get-FileHash -Algorithm SHA256 -LiteralPath $f.FullName).Hash.ToLowerInvariant()
        $entries += "$rel=$sha"
    }
    if ($entries.Count -eq 0) { return '<EMPTY>' }
    return (@($entries | Sort-Object) -join "`n")
}
function Assert-ProtectedUnchanged() {
    foreach ($name in $Protected) {
        $after = Get-SkillSnapshot (Join-Path $dstRoot $name)
        if ($after -ne $protectedBefore[$name]) {
            Fail "protected skill '$name' changed or disappeared during the install"
        }
    }
    Write-Output ("T-0398 protected verification OK: {0} skills byte-identical ({1} present)." -f $Protected.Count, @($Protected | Where-Object { $protectedBefore[$_] -notin @('<MISSING>', '<EMPTY>') }).Count)
}
$protectedBefore = @{}
foreach ($name in $Protected) {
    $protectedBefore[$name] = Get-SkillSnapshot (Join-Path $dstRoot $name)
}
$destination = Join-Path $dstRoot $InstallName
if (Test-Path -LiteralPath $destination) {
    Fail "$InstallName already exists at $destination; remove it deliberately before re-installing"
}

# ---------------------------------------------------------------- manifest
# Keyed by repo-relative path, never by hash: the corpus contains identical
# files with the same SHA-256, so a hash-keyed map would lose 37 entries.
$expected = @{}
$verdicts = @{}
foreach ($row in @(Import-Csv -LiteralPath $manifestPath)) {
    $expected[$row.relpath] = $row.sha256.ToLowerInvariant()
    $verdicts[$row.relpath] = $row.verdict
}
# Fail on a truncated or altered manifest before touching any staged file.
$manifestKeys = @($expected.Keys | Where-Object {
    $_ -eq 'LICENSE' -or $_.StartsWith('skills/taste-skill/')
})
if ($manifestKeys.Count -ne $ExpectedFileCount) { Fail "Expected $ExpectedFileCount install manifest keys, found $($manifestKeys.Count); manifest is truncated or altered" }
if (@($manifestKeys | Where-Object { $verdicts[$_] -ne 'safe' }).Count -gt 0) { Fail 'Manifest contains a non-safe verdict' }
# Map staged relative path -> repository relative path used by the manifest.
function Get-ManifestKey([string] $rel) {
    if ($rel -eq 'LICENSE') { return 'LICENSE' }
    return 'skills/taste-skill/' + $rel
}

# ---------------------------------------------------------------- allowlist and pre-hash
$plan = New-Object System.Collections.Generic.List[object]
$sourceFiles = @(Get-ChildItem -LiteralPath $src -Recurse -File -Force)
if ($sourceFiles.Count -eq 0) { Fail 'Staged tree contains no files' }

foreach ($file in $sourceFiles) {
    $rel = $file.FullName.Substring($src.Length).TrimStart([System.IO.Path]::DirectorySeparatorChar).Replace([System.IO.Path]::DirectorySeparatorChar, '/')
    if ([string]::IsNullOrWhiteSpace($rel)) { Fail 'Empty relative path' }
    if ($rel.StartsWith('/') -or $rel -match '(^|/)\.\.(/|$)') { Fail "Unsafe relative path: $rel" }
    if ($file.Attributes -band [System.IO.FileAttributes]::ReparsePoint) { Fail "Refusing a link in the staged tree: $rel" }
    if ($rel -notmatch $AllowedPrefix) { Fail "Path outside the allowlist: $rel" }
    $ext = [System.IO.Path]::GetExtension($file.Name).ToLowerInvariant()
    if ($AllowedExt -notcontains $ext) { Fail "Extension outside the allowlist: $rel" }

    $key = Get-ManifestKey $rel
    $sha = (Get-FileHash -Algorithm SHA256 -LiteralPath $file.FullName).Hash.ToLowerInvariant()
    if (-not $expected.ContainsKey($key)) { Fail "No audited manifest entry for $rel ($key)" }
    if ($verdicts[$key] -ne 'safe') { Fail "Manifest verdict for $rel is not safe: $($verdicts[$key])" }
    if ($expected[$key] -ne $sha) { Fail "Source hash mismatch for $rel" }
    $plan.Add([pscustomobject]@{ Rel = $rel; Source = $file.FullName; Sha = $sha })
}
if ($sourceFiles.Count -ne $ExpectedFileCount) { Fail "Expected $ExpectedFileCount staged files, found $($sourceFiles.Count)" }
if ($plan.Count -ne $ExpectedFileCount) { Fail "Expected $ExpectedFileCount allowlisted files, found $($plan.Count)" }

# Require every audited path that belongs in the installed skill to be present.
$stagedKeys = @($plan | ForEach-Object { Get-ManifestKey $_.Rel })
if (@($stagedKeys | Select-Object -Unique).Count -ne $ExpectedFileCount) { Fail 'Staged keys are not unique' }
foreach ($key in $manifestKeys) {
    if ($stagedKeys -notcontains $key) { Fail "Audited file missing from staged tree: $key" }
}

# ---------------------------------------------------------------- print manifest
Write-Output "T-0398 hash manifest ($($plan.Count) files, SHA-256):"
foreach ($item in $plan) { Write-Output ("{0}  {1}" -f $item.Sha, $item.Rel) }
Assert-ProtectedUnchanged

if ($DryRun) {
    Write-Output "T-0398 DRY RUN OK: $($plan.Count) files validated; nothing written."
    return
}

# ---------------------------------------------------------------- atomic copy
# Build in a temporary sibling, verify, then rename. A failure removes only the
# temporary directory, never a partial $destination.
$tempDir = Join-Path $dstRoot ('.{0}.tmp-{1}' -f $InstallName, $PID)
if (Test-Path -LiteralPath $tempDir) { Fail "Temporary directory already exists: $tempDir" }
try {
    New-Item -ItemType Directory -Path $tempDir -Force | Out-Null
    foreach ($item in $plan) {
        $destFile = Join-Path $tempDir ($item.Rel -replace '/', [System.IO.Path]::DirectorySeparatorChar)
        $parent = Split-Path -Parent $destFile
        if (-not (Test-Path -LiteralPath $parent)) { New-Item -ItemType Directory -Path $parent -Force | Out-Null }
        Copy-Item -LiteralPath $item.Source -Destination $destFile -Force
        $after = (Get-FileHash -Algorithm SHA256 -LiteralPath $destFile).Hash.ToLowerInvariant()
        if ($after -ne $item.Sha) { Fail "Installed hash mismatch for $($item.Rel)" }
    }
    Assert-ProtectedUnchanged
    if (Test-Path -LiteralPath $destination) { Fail "$InstallName appeared at $destination during the copy" }
    Move-Item -LiteralPath $tempDir -Destination $destination
} catch {
    if (Test-Path -LiteralPath $tempDir) {
        Remove-Item -LiteralPath $tempDir -Recurse -Force -ErrorAction SilentlyContinue
    }
    throw
}
Write-Output "T-0398 INSTALL OK: $($plan.Count) files copied to $destination; all hashes match."
Write-Output 'Nothing from the source repository was executed. Start a fresh OpenCode session to confirm discovery.'
