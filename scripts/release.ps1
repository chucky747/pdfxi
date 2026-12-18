<#
.SYNOPSIS
Read-only preflight by default. -Prepare builds locally. -Publish promotes a verified draft.
.DESCRIPTION
Run from the repository root. Only -Publish can write to GitHub.
Public discovery cannot see drafts. It permits local builds but never certifies
a version for publication. See docs/releases/windows.md.
#>
[CmdletBinding(DefaultParameterSetName='Prepare')]
param(
    [Parameter(ParameterSetName='Prepare')][switch]$Prepare,
    [Parameter(ParameterSetName='Publish')][switch]$Publish,
    [Parameter(ParameterSetName='Publish')][string]$Qualification,
    [Parameter(ParameterSetName='Publish')][string]$ApprovedSha256,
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

function Assert-Qualification($Proof,$Sha,$Digest) {
    # Require explicit typed results: absent counts must not become zero.
    foreach ($field in 'windows','fuzz','ci','legal','reproducible') {
        if ($Proof.$field -isnot [string] -or $Proof.$field -cne 'PASS') {
            throw "Missing qualification: $field"
        }
    }
    if ($Proof.commit -isnot [string] -or $Proof.commit -cne $Sha -or
        $Proof.installer -isnot [string] -or $Proof.installer -cne $Digest -or
        $Proof.review -isnot [string] -or $Proof.review -cne 'ACCEPT' -or
        !($Proof.skips -is [int] -or $Proof.skips -is [long]) -or $Proof.skips -ne 0 -or
        !($Proof.fuzzHours -is [int] -or $Proof.fuzzHours -is [long]) -or $Proof.fuzzHours -lt 24) {
        throw 'Invalid qualification, digest, duration or skip count'
    }
}

function Read-DraftState($Tag,$Expected,$Body,[bool]$Draft) {
    # gh writes UTF-8 JSON. Windows PowerShell decodes native stdout using
    # the console code page, which can otherwise corrupt non-ASCII notes.
    $previousEncoding = [Console]::OutputEncoding
    try {
        [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
        $json = & gh.exe release view $Tag --repo github.com/chucky747/pdfxi --json databaseId,tagName,isDraft,isPrerelease,body,assets,url
        if ($LASTEXITCODE) { throw 'Release read failed' }
    } finally {
        [Console]::OutputEncoding = $previousEncoding
    }
    # PowerShell can unwrap singleton arrays or coerce 0 to false. Check the
    # JSON root before conversion and scalar types before comparing values.
    $text = ($json -join "`n").Trim()
    if (!$text.StartsWith('{')) { throw 'Unexpected release state: expected one object' }
    try { $state = ConvertFrom-Json -InputObject $text -ErrorAction Stop }
    catch { throw 'Unexpected release state: invalid JSON' }
    if ($state.tagName -isnot [string] -or $state.tagName -cne $Tag -or
        $state.isDraft -isnot [bool] -or $state.isDraft -ne $Draft -or
        $state.isPrerelease -isnot [bool] -or $state.isPrerelease -or
        $state.body -isnot [string] -or $state.body.Trim() -cne $Body.Trim() -or
        (!$Draft -and $state.url -isnot [string]) -or
        ($state.databaseId -isnot [int] -and $state.databaseId -isnot [long]) -or
        $state.databaseId -le 0 -or $state.assets -isnot [array] -or
        $state.assets.Count -ne $Expected.Count) {
        throw 'Unexpected release state, notes or asset count'
    }
    foreach ($asset in $state.assets) {
        if ($asset -isnot [System.Management.Automation.PSCustomObject] -or
            $asset.state -isnot [string] -or $asset.state -cne 'uploaded' -or
            $asset.name -isnot [string] -or [string]::IsNullOrWhiteSpace($asset.name) -or
            $asset.digest -isnot [string] -or $asset.digest -cnotmatch '\Asha256:[0-9a-f]{64}\z') {
            throw 'Invalid release asset metadata'
        }
    }
    foreach ($key in $Expected.Keys) {
        $match = @($state.assets | Where-Object { $_.name -ceq $key })
        if ($match.Count -ne 1 -or $match[0].digest -cne "sha256:$($Expected[$key])") {
            throw "Release digest mismatch: $key"
        }
    }
    return $state
}

function Assert-Tag($Tag,$Sha) {
    $refs = @(Read-Git ls-remote origin refs/heads/main "refs/tags/$Tag" "refs/tags/$Tag^{}")
    if ($refs -cnotcontains "$Sha`trefs/heads/main" -or
        $refs -cnotcontains "$Sha`trefs/tags/$Tag^{}" -or
        (Read-Git rev-parse "refs/tags/$Tag^{commit}") -cne $Sha) {
        throw 'Release requires matching main and peeled annotated tag'
    }
}

function Publish-VerifiedDraft {
    if ($Commit -cne $sha -or $ApprovedSha256 -cnotmatch '^[0-9a-f]{64}$' -or !$Qualification -or !$OutputDir) {
        throw 'Explicit commit, approved SHA-256, qualification and output directory required'
    }
    $dir = (Resolve-Path -LiteralPath $OutputDir).Path
    Assert-Payload $dir $version
    $proof = Get-Content -LiteralPath $Qualification -Raw | ConvertFrom-Json
    Assert-Qualification $proof $sha $ApprovedSha256
    $expected = @{}
    foreach ($file in $name,"$name.sha256",'manifest.json') {
        $expected[$file] = (Get-FileHash -LiteralPath (Join-Path $dir $file)).Hash.ToLowerInvariant()
    }
    if ($expected[$name] -cne $ApprovedSha256 -or
        (Get-Content -Raw -LiteralPath (Join-Path $dir "$name.sha256")).Trim() -cne "$ApprovedSha256  $name") {
        throw 'Approval does not match installer and sidecar'
    }
    $notes = Read-ReleaseNotes $PWD.Path $version
    Assert-Tag $tag $sha
    & cargo xtask goal-verify --all
    if ($LASTEXITCODE) { throw 'Full release verification failed' }
    $draft = Read-DraftState $tag $expected $notes $true
    $scratch = Join-Path ([IO.Path]::GetTempPath()) ("pdfxi-draft-" + [guid]::NewGuid())
    $null = New-Item -ItemType Directory -Path $scratch
    try {
        foreach ($file in $expected.Keys) {
            & gh.exe release download $tag --repo github.com/chucky747/pdfxi --pattern $file --dir $scratch
            if ($LASTEXITCODE -or (Get-FileHash -LiteralPath (Join-Path $scratch $file)).Hash -ne $expected[$file]) {
                throw "Draft download mismatch: $file"
            }
        }
    } finally { Remove-Item -LiteralPath $scratch -Recurse -Force }
    Assert-Tag $tag $sha
    if ((Read-Git rev-parse HEAD) -cne $sha -or (Read-Git status --porcelain --untracked-files=all) -or
        (Read-DraftState $tag $expected $notes $true).databaseId -ne $draft.databaseId) {
        throw 'Source or draft changed'
    }
    # Address only the exact draft ID verified above; never create a release.
    & gh.exe api --hostname github.com --method PATCH "repos/chucky747/pdfxi/releases/$($draft.databaseId)" -F draft=false --silent
    if ($LASTEXITCODE) { throw 'Publication status unknown; inspect before retrying' }
    $public = Read-DraftState $tag $expected $notes $false
    if ($public.databaseId -ne $draft.databaseId -or $public.url -cne "https://github.com/chucky747/pdfxi/releases/tag/$tag") {
        throw 'Published release identity mismatch'
    }
    $public.url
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

function Read-ReleaseNotes($Root,$Version) {
    $path = Join-Path $Root "docs/releases/$Version.md"
    if (!(Test-Path -LiteralPath $path -PathType Leaf)) { throw "Missing release notes: $Version" }
    $notes = Get-Content -Raw -Encoding UTF8 -LiteralPath $path
    $parts = $notes -split '\r?\n',2
    if ($parts.Count -ne 2 -or $parts[0].Trim() -cne "# PDFXI $Version release notes" -or
        [string]::IsNullOrWhiteSpace($parts[1])) { throw "Invalid release notes: $Version" }
    return $notes
}

function Assert-ReleaseMaterials($Root,$Stage,$Data) {
    foreach ($src in 'LICENSE','NOTICE','README.md','docs/THIRD_PARTY.md','deny.toml') {
        $original = Join-Path $Root $src
        $copy = Join-Path $Stage (Split-Path $src -Leaf)
        if (!(Test-Path -LiteralPath $copy -PathType Leaf) -or !(Get-Item -LiteralPath $copy).Length -or
            (Get-FileHash -LiteralPath $copy).Hash -ne (Get-FileHash -LiteralPath $original).Hash) {
            throw "Missing or inconsistent release material: $src"
        }
    }
    $lock = Join-Path $Root 'Cargo.lock'
    if ($Data.cargo_lock_sha256 -isnot [string] -or $Data.cargo_lock_sha256 -ne (Get-FileHash -LiteralPath $lock).Hash) {
        throw 'Wrong Cargo.lock digest'
    }
    $packages = (Get-Content -Raw -LiteralPath $lock) -split '(?m)^\[\[package\]\]\s*$'
    $index = 0
    foreach ($package in ($packages | Select-Object -Skip 1)) {
        if ($package -cnotmatch '(?m)^name = "([^"]+)"\r?\nversion = "([^"]+)"' -or
            $Data.crates -isnot [array] -or $Data.crates[$index] -isnot [string] -or
            $Data.crates[$index] -cne "$($Matches[1])@$($Matches[2])") { throw 'Wrong crate inventory' }
        $index++
    }
    if (!$index -or $Data.crates.Count -ne $index) { throw 'Wrong crate inventory length' }

    # Independent pins derived from the checksum-verified chromium/8165 distribution.
    $pin = '31d249b8535dd5f351ae7f4b714dc4bb1d76b6069b321a309bc99271dd65f566'
    $fields = @{tag='chromium/8165';dll='pdfium.dll';licences='pdfium-licenses\'}
    foreach ($key in $fields.Keys) {
        if ($Data.pdfium.$key -isnot [string] -or $Data.pdfium.$key -cne $fields[$key]) { throw "PDFium pin: $key" }
    }
    if ($Data.pdfium.sha256 -isnot [string] -or $Data.pdfium.sha256 -ne $pin -or
        (Get-FileHash -LiteralPath (Join-Path $Stage 'pdfium.dll')).Hash -ne $pin) { throw 'PDFium pin: DLL digest' }
    $folder = Join-Path $Stage 'pdfium-licenses'
    if (!(Test-Path -LiteralPath $folder -PathType Container)) { throw 'Missing PDFium license inventory' }
    [string[]]$names = @(Get-ChildItem -LiteralPath $folder -Force -File | ForEach-Object Name)
    [Array]::Sort($names,[StringComparer]::Ordinal)
    $lines = foreach ($name in $names) {
        $hash = (Get-FileHash -LiteralPath (Join-Path $folder $name)).Hash.ToLowerInvariant()
        "${name}:$hash`n"
    }
    $stream = [IO.MemoryStream]::new([Text.Encoding]::UTF8.GetBytes(($lines -join '')))
    try { $inventory = (Get-FileHash -InputStream $stream).Hash } finally { $stream.Dispose() }
    if ($inventory -ne '87e3d3842b9e58964225d1a5753defbc78d90f8a821025dd8e59e83986e202eb') {
        throw 'Wrong PDFium license inventory'
    }
}

function Assert-Payload([string]$Directory,[string]$Version,[string]$Root=$PWD.Path) {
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
    Assert-ReleaseMaterials $Root $stage $data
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
"PublishRequested=$([bool]$Publish); full verification, fuzz, installer tests and approval required"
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
if ($Publish) {
    Assert-Preflight $origin $branch $dirty $false '6' $releases.Access ($tags -contains 'refs/heads/main')
    if ($releases.Tags -cnotcontains $tag) { throw 'No matching release draft' }
    Publish-VerifiedDraft
    return
}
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
