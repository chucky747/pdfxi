<#
.SYNOPSIS
Read-only Windows release preflight. -Prepare creates a local installer only.
.DESCRIPTION
Run from the repository root. No tag, upload or GitHub write is performed.
Public discovery cannot see drafts. It permits local builds but never certifies
a version for publication. See docs/releases/windows.md.
#>
[CmdletBinding()]
param(
    [switch]$Prepare,
    [string]$OutputDir,
    [string]$Commit
)
$ErrorActionPreference = 'Stop'

function Assert-Preflight {
    param($Origin,$Branch,$Dirty,$Collision,$Compiler,$Access,$RemoteOK,[switch]$LocalOnly)
    if ($Origin -cnotmatch '^https://github\.com/chucky747/pdfxi(?:\.git)?$') { throw 'Unexpected origin' }
    if ($Branch -cne 'main') { throw 'Use main' }
    if ($Dirty) { throw 'Dirty working tree' }
    if ($Compiler -ne '6') { throw 'Inno Setup 6 compiler required' }
    if (!$RemoteOK) { throw 'Remote network check failed' }
    if ($Collision) { throw 'Tag or release collision' }
    if ($Access -ne 'authenticated' -and !($LocalOnly -and $Access -eq 'public')) {
        throw 'GitHub authentication required'
    }
}

function Read-Git {
    $result = & git @args
    if ($LASTEXITCODE) { throw "Git read failed: $($args[0])" }
    $result
}

function Read-Releases {
    # gh handles authentication. Do not send credentials to arbitrary remotes.
    if (Get-Command gh.exe -CommandType Application -ErrorAction SilentlyContinue) {
        $repo = 'repos/chucky747/pdfxi'
        $push = & gh.exe api --hostname github.com --method GET $repo --jq '.permissions.push'
        if ($LASTEXITCODE -or $push -ne 'true') { throw 'GitHub authentication or write access missing' }
        $tags = & gh.exe api --hostname github.com --method GET --paginate "$repo/releases?per_page=100" --jq '.[].tag_name'
        if ($LASTEXITCODE) { throw 'GitHub release network check failed' }
        return @{Access='authenticated'; Tags=@($tags)}
    }
    $tags = @()
    $page = 1
    do {
        $url = "https://api.github.com/repos/chucky747/pdfxi/releases?per_page=100&page=$page"
        $rows = Invoke-RestMethod -Uri $url -Method Get -TimeoutSec 30 -MaximumRedirection 0
        if ($rows -isnot [array]) { throw 'Unexpected release response' }
        foreach ($row in $rows) { $tags += $row.tag_name }
        $page++
        if ($page -gt 100) { throw 'Release pagination limit reached' }
    } while ($rows.Count -eq 100)
    return @{Access='public'; Tags=$tags}
}

function Assert-Payload([string]$Directory,[string]$Version) {
    $stage = Join-Path $Directory staging
    $manifest = Join-Path $Directory manifest.json
    $data = Get-Content -Raw -LiteralPath $manifest | ConvertFrom-Json
    if ($data.package -ne 'pdfxi-setup' -or $data.version -ne $Version -or
        (Get-FileHash $manifest).Hash -ne (Get-FileHash "$stage/manifest.json").Hash) {
        throw 'Wrong package manifest'
    }
    $files = @(Get-ChildItem -LiteralPath $stage -File -Force -Recurse)
    $paths = @{}
    foreach ($entry in $data.files) {
        if ($entry.path -match '(^[\\/]|:|(^|[\\/])\.\.?([\\/]|$))' -or $paths.ContainsKey($entry.path)) {
            throw 'Invalid manifest path'
        }
        $paths.Add($entry.path,$entry.sha256)
    }
    if ($files.Count -ne 1 + $paths.Count) { throw 'Unexpected payload size' }
    foreach ($file in $files) {
        $key = $file.FullName.Substring($stage.Length + 1)
        if ($key -eq 'manifest.json') { continue }
        if ((Get-FileHash -LiteralPath $file.FullName).Hash -ne $paths[$key]) { throw "Payload mismatch: $key" }
    }
    foreach ($name in 'pdfxi.exe','pdfxi-ui.exe','pdfium.dll','NOTICE','LICENSE','THIRD_PARTY.md') {
        if (!$paths.ContainsKey($name)) { throw "Missing $name" }
    }
}

if ($MyInvocation.InvocationName -eq '.') { return }
if ((Resolve-Path .).Path -ne (Split-Path $PSScriptRoot -Parent)) { throw 'Run from repository root' }
. "$PSScriptRoot/env.ps1" -Lane integrator | Out-Null
$sha = Read-Git rev-parse HEAD
$origin = Read-Git remote get-url origin
$branch = Read-Git branch --show-current
$dirty = [bool](Read-Git --no-optional-locks status --porcelain --untracked-files=all)
$toml = Get-Content Cargo.toml -Raw
if ($toml -notmatch '(?m)^\[workspace\.package\]\s*(?:[^\[]*?)^version\s*=\s*"(\d+\.\d+\.\d+)"') {
    throw 'Missing workspace version'
}
$version = $Matches[1]
$name = "pdfxi-setup-$version-windows-x86_64.exe"
"Version=$version commit=$sha branch=$branch dirty=$dirty"
"Assets=$name $name.sha256 manifest.json"
"Publish=disabled; full verification, fuzz, installer tests and approval required"
if ($origin -cnotmatch '^https://github\.com/chucky747/pdfxi(?:\.git)?$') { throw 'Unexpected origin' }
$rust = & rustc -Vv
if ($LASTEXITCODE -or $rust -notcontains 'host: x86_64-pc-windows-gnu') { throw 'Windows GNU Rust required' }
$rust[0]
& cargo -V
if ($LASTEXITCODE) { throw 'Cargo unavailable' }
& powershell.exe -NoProfile -File scripts/package.ps1 -ReleaseCheck
if ($LASTEXITCODE) { throw 'Release prerequisites failed' }
$drive = (Get-Item .).PSDrive
"FreeGiB=$([math]::Floor($drive.Free / 1GB)) signingRequested=$([bool]$env:PDFXI_SIGN_THUMBPRINT)"
if ($drive.Free -lt 50GB) { throw 'Less than 50 GiB free' }
$remote = @(Read-Git ls-remote --refs origin refs/heads/main 'refs/tags/*')
$tags = @($remote | ForEach-Object { ($_ -split '\s+')[1] })
$releases = Read-Releases
$tag = "v$version"
$collision = ($tags -contains "refs/tags/$tag") -or [bool](Read-Git tag --list $tag) -or ($releases.Tags -contains $tag)
"GitHub=$($releases.Access) collision=$collision remoteMain=$($remote -match 'refs/heads/main$')"
if ($releases.Access -eq 'public') { 'Drafts=unknown; install authenticated GitHub CLI before publication' }
Assert-Preflight $origin $branch $dirty $collision '6' $releases.Access ($tags -contains 'refs/heads/main') -LocalOnly
if (!$Prepare) { 'DRY RUN: local preparation eligible; no changes'; return }
if ($Commit -cne $sha -or !$OutputDir) { throw 'Supply -Commit matching full HEAD and a fresh -OutputDir' }
$out = [IO.Path]::GetFullPath($OutputDir)
& powershell.exe -NoProfile -File scripts/package.ps1 -InstallerOnly -OutputDir $out
if ($LASTEXITCODE) { throw 'Installer build failed' }
Assert-Payload $out $version
$exe = Join-Path $out $name
$hash = (Get-FileHash -LiteralPath $exe).Hash.ToLowerInvariant()
if ((Get-Content -LiteralPath "$exe.sha256" -Raw).Trim() -cne "$hash  $name") { throw 'Invalid checksum' }
foreach ($path in $exe,"$out/staging/pdfxi.exe","$out/staging/pdfxi-ui.exe") {
    $sig = Get-AuthenticodeSignature -LiteralPath $path
    if ($env:PDFXI_SIGN_THUMBPRINT) {
        if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Thumbprint -ne $env:PDFXI_SIGN_THUMBPRINT) {
            throw 'Signature mismatch'
        }
    } elseif ($sig.Status -ne 'NotSigned') { throw 'Unexpected signature on unsigned build' }
    "Signature $(Split-Path $path -Leaf) $($sig.Status)"
}
if ((Read-Git rev-parse HEAD) -ne $sha -or (Read-Git status --porcelain --untracked-files=all)) {
    throw 'Source changed during packaging'
}
if (Get-ChildItem -LiteralPath $out -Recurse -Filter '*.zip') { throw 'Unexpected archive' }
"PREPARED commit=$sha sha256=$hash installer=$exe"
