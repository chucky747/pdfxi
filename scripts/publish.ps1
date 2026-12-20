<#
.SYNOPSIS
Dry-run, prepare a private GitHub draft, or publish an explicitly approved PDFXI release.

.DESCRIPTION
Run from the repository root with Windows PowerShell 5.1 and an authenticated
GitHub CLI on PATH. DryRun is the default and makes no GitHub writes. Draft
creates or resumes one private draft with exactly the three named assets.
Publish promotes an existing, fully verified draft only with an explicit
commit, installer digest, qualification record and approval. Credentials are
handled only by gh; no token is read, printed or passed as an argument.
See docs/releases/publication.md.
#>
[CmdletBinding()]
param(
    [ValidateSet('DryRun','Draft','Publish')][string]$Mode = 'DryRun',
    [string]$Commit,
    [string]$OutputDir,
    [string]$Qualification,
    [string]$ApprovedSha256
)
$ErrorActionPreference = 'Stop'

function Read-Git {
    $result = & git @args
    if ($LASTEXITCODE) { throw "Git read failed" }
    $result
}

function Invoke-Gh {
    param([string[]]$Arguments)
    $oldPreference = $ErrorActionPreference
    $previousEncoding = [Console]::OutputEncoding
    try {
        [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
        $ErrorActionPreference = 'Continue'
        $lines = @(& gh.exe @Arguments 2>&1 | ForEach-Object { $_.ToString() })
        $code = $LASTEXITCODE
    } finally {
        [Console]::OutputEncoding = $previousEncoding
        $ErrorActionPreference = $oldPreference
    }
    return @{ ExitCode = $code; Lines = $lines }
}

function Assert-QualificationRecord($Proof, [string]$Sha, [string]$Digest, [string]$ManifestDigest, [string]$Signing = 'NotSigned') {
    foreach ($field in 'windows','fuzz','ci','legal','reproducible') {
        if ($Proof.$field -isnot [string] -or $Proof.$field -cne 'PASS') {
            throw "Missing qualification: $field"
        }
    }
    if ($Proof.commit -isnot [string] -or $Proof.commit -cne $Sha -or
        $Proof.installer -isnot [string] -or $Proof.installer -cne $Digest -or
        $Proof.manifestSha256 -isnot [string] -or $Proof.manifestSha256 -cnotmatch '^[0-9a-f]{64}$' -or
        $Proof.manifestSha256 -cne $ManifestDigest -or
        $Proof.signing -isnot [string] -or $Proof.signing -cne $Signing -or
        $Signing -cnotin @('NotSigned','Valid') -or
        $Proof.review -isnot [string] -or $Proof.review -cne 'ACCEPT' -or
        !($Proof.skips -is [int] -or $Proof.skips -is [long]) -or $Proof.skips -ne 0) {
        throw 'Invalid qualification, manifest binding, signing status, digest or skip count'
    }
}

function Read-ReleaseNotes($Root, [string]$Version) {
    $path = Join-Path $Root "docs/releases/$Version.md"
    if (!(Test-Path -LiteralPath $path -PathType Leaf)) { throw "Missing release notes: $Version" }
    $notes = Get-Content -Raw -Encoding UTF8 -LiteralPath $path
    $parts = $notes -split '\r?\n', 2
    if ($parts.Count -ne 2 -or $parts[0].Trim() -cne "# PDFXI $Version release notes" -or
        [string]::IsNullOrWhiteSpace($parts[1])) {
        throw "Invalid release notes: $Version"
    }
    return $notes
}

function Assert-ReleaseMaterials($Root, $Stage, $Data) {
    foreach ($src in 'LICENSE','NOTICE','README.md','docs/THIRD_PARTY.md','deny.toml') {
        $original = Join-Path $Root $src
        $copy = Join-Path $Stage (Split-Path $src -Leaf)
        if (!(Test-Path -LiteralPath $copy -PathType Leaf) -or !(Get-Item -LiteralPath $copy).Length -or
            (Get-FileHash -LiteralPath $copy).Hash -ne (Get-FileHash -LiteralPath $original).Hash) {
            throw "Missing or inconsistent release material: $src"
        }
    }
    $lock = Join-Path $Root 'Cargo.lock'
    if ($Data.cargo_lock_sha256 -isnot [string] -or
        $Data.cargo_lock_sha256 -ne (Get-FileHash -LiteralPath $lock).Hash) {
        throw 'Wrong Cargo.lock digest'
    }
    $packages = (Get-Content -Raw -LiteralPath $lock) -split '(?m)^\[\[package\]\]\s*$'
    $index = 0
    foreach ($package in ($packages | Select-Object -Skip 1)) {
        if ($package -cnotmatch '(?m)^name = "([^"]+)"\r?\nversion = "([^"]+)"' -or
            $Data.crates -isnot [array] -or $Data.crates[$index] -isnot [string] -or
            $Data.crates[$index] -cne "$($Matches[1])@$($Matches[2])") {
            throw 'Wrong crate inventory'
        }
        $index++
    }
    if (!$index -or $Data.crates.Count -ne $index) { throw 'Wrong crate inventory length' }
    $pin = '31d249b8535dd5f351ae7f4b714dc4bb1d76b6069b321a309bc99271dd65f566'
    $fields = @{ tag = 'chromium/8165'; dll = 'pdfium.dll'; licences = 'pdfium-licenses\' }
    foreach ($key in $fields.Keys) {
        if ($Data.pdfium.$key -isnot [string] -or $Data.pdfium.$key -cne $fields[$key]) {
            throw "PDFium pin: $key"
        }
    }
    if ($Data.pdfium.sha256 -isnot [string] -or $Data.pdfium.sha256 -ne $pin -or
        (Get-FileHash -LiteralPath (Join-Path $Stage 'pdfium.dll')).Hash -ne $pin) {
        throw 'PDFium pin: DLL digest'
    }
    $folder = Join-Path $Stage 'pdfium-licenses'
    if (!(Test-Path -LiteralPath $folder -PathType Container)) {
        throw 'Missing PDFium license inventory'
    }
    [string[]]$names = @(Get-ChildItem -LiteralPath $folder -Force -File | ForEach-Object Name)
    [Array]::Sort($names, [StringComparer]::Ordinal)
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

function Assert-Payload($Directory, [string]$Version, [string]$Root = $PWD.Path) {
    $stage = Join-Path $Directory 'staging'
    $manifest = Join-Path $Directory 'manifest.json'
    $name = "pdfxi-setup-$Version-windows-x86_64.exe"
    if (!(Test-Path -LiteralPath $manifest -PathType Leaf) -or
        !(Test-Path -LiteralPath $stage -PathType Container)) {
        throw 'Missing candidate payload'
    }
    $allowed = @('staging', $name, "$name.sha256", 'manifest.json')
    foreach ($item in Get-ChildItem -LiteralPath $Directory -Force) {
        if ($allowed -cnotcontains $item.Name) { throw "Unexpected output entry: $($item.Name)" }
    }
    if (Get-ChildItem -LiteralPath $Directory -Recurse -Force -Filter '*.zip') {
        throw 'Unexpected archive in release candidate'
    }
    $data = Get-Content -Raw -LiteralPath $manifest | ConvertFrom-Json
    if ($data.package -cne 'pdfxi-setup' -or $data.version -cne $Version -or
        $data.host -cne 'windows/x86_64' -or
        (Get-FileHash -LiteralPath $manifest).Hash -ne
        (Get-FileHash -LiteralPath (Join-Path $stage 'manifest.json')).Hash) {
        throw 'Wrong package manifest'
    }
    $files = @(Get-ChildItem -LiteralPath $stage -File -Force -Recurse)
    $paths = @{}
    foreach ($entry in $data.files) {
        if ($entry.path -cnotmatch '^[A-Za-z0-9._/\\-]+$' -or
            $entry.path -match '(^[\\/]|:|(^|[\\/])\.\.?([\\/]|$))' -or
            $paths.ContainsKey($entry.path) -or $entry.sha256 -cnotmatch '^[0-9a-fA-F]{64}$') {
            throw 'Invalid manifest path'
        }
        $paths.Add($entry.path, $entry.sha256)
    }
    if ($files.Count -ne 1 + $paths.Count) { throw 'Unexpected payload size' }
    foreach ($file in $files) {
        $key = $file.FullName.Substring($stage.Length + 1)
        if ($key -ceq 'manifest.json') { continue }
        if (!$paths.ContainsKey($key) -or
            (Get-FileHash -LiteralPath $file.FullName).Hash -ne $paths[$key]) {
            throw "Payload mismatch: $key"
        }
    }
    foreach ($required in 'pdfxi.exe','pdfxi-ui.exe','pdfium.dll','NOTICE','LICENSE','THIRD_PARTY.md') {
        if (!$paths.ContainsKey($required)) { throw "Missing $required" }
    }
    Assert-ReleaseMaterials $Root $stage $data

    $installerPath = Join-Path $Directory $name
    if (!(Test-Path -LiteralPath $installerPath -PathType Leaf)) { throw "Missing $name" }
    $installerHash = (Get-FileHash -LiteralPath $installerPath).Hash.ToLowerInvariant()
    $sidecar = (Get-Content -Raw -LiteralPath "$installerPath.sha256").Trim()
    if ($sidecar -cne "$installerHash  $name") { throw 'Invalid installer checksum sidecar' }
    $manifestHash = (Get-FileHash -LiteralPath $manifest).Hash.ToLowerInvariant()
    return @{
        Name = $name
        Installer = $installerPath
        InstallerHash = $installerHash
        ManifestHash = $manifestHash
        Assets = @(
            @{ Name = $name; Path = $installerPath; Sha256 = $installerHash },
            @{ Name = "$name.sha256"; Path = "$installerPath.sha256"; Sha256 = (Get-FileHash -LiteralPath "$installerPath.sha256").Hash.ToLowerInvariant() },
            @{ Name = 'manifest.json'; Path = $manifest; Sha256 = $manifestHash }
        )
    }
}

function Assert-Tag([string]$Tag, [string]$Sha) {
    $refs = @(Read-Git ls-remote origin refs/heads/main "refs/tags/$Tag" "refs/tags/$Tag^{}")
    if ($refs -cnotcontains "$Sha`trefs/heads/main" -or
        $refs -cnotcontains "$Sha`trefs/tags/$Tag^{}" -or
        (Read-Git rev-parse "refs/tags/$Tag^{commit}") -cne $Sha) {
        throw 'Release requires matching main and peeled annotated tag'
    }
}

function Assert-PushAccess {
    $result = Invoke-Gh @('api','--hostname','github.com','--method','GET','repos/chucky747/pdfxi','--jq','.permissions.push')
    if ($result.ExitCode -or ($result.Lines -join '').Trim() -cne 'true') {
        throw 'GitHub authentication or write access missing'
    }
}

function Read-ReleaseRecord([string]$Tag) {
    $result = Invoke-Gh @('release','view',$Tag,'--repo','github.com/chucky747/pdfxi','--json','databaseId,tagName,isDraft,isPrerelease,body,assets,url')
    if ($result.ExitCode) {
        if (($result.Lines -join ' ') -match '(?i)release not found') { return $null }
        throw 'GitHub release read failed'
    }
    $text = ($result.Lines -join "`n").Trim()
    if (!$text.StartsWith('{')) { throw 'Unexpected release state: expected one object' }
    try { $state = ConvertFrom-Json -InputObject $text -ErrorAction Stop }
    catch { throw 'Unexpected release state: invalid JSON' }
    if ($state.tagName -isnot [string] -or
        $state.isDraft -isnot [bool] -or $state.isPrerelease -isnot [bool] -or
        $state.body -isnot [string] -or
        ($state.databaseId -isnot [int] -and $state.databaseId -isnot [long]) -or
        $state.databaseId -le 0 -or $state.assets -isnot [array]) {
        throw 'Unexpected release state'
    }
    foreach ($asset in $state.assets) {
        if ($asset -isnot [System.Management.Automation.PSCustomObject] -or
            $asset.name -isnot [string] -or [string]::IsNullOrWhiteSpace($asset.name) -or
            $asset.state -isnot [string] -or
            ($null -ne $asset.digest -and ($asset.digest -isnot [string] -or
                ($asset.digest -and $asset.digest -cnotmatch '\Asha256:[0-9a-f]{64}\z')))) {
            throw 'Invalid release asset metadata'
        }
    }
    return $state
}

function Assert-DraftMetadata($Release, [string]$Tag, [string]$Body, [bool]$Draft = $true) {
    if ($Release.tagName -cne $Tag -or $Release.isDraft -ne $Draft -or
        $Release.isPrerelease -ne $false -or $Release.body.Trim() -cne $Body.Trim()) {
        throw 'Unexpected draft metadata or notes'
    }
}

function Get-DraftPlan($Release, $Expected) {
    $names = @{}
    foreach ($asset in $Release.assets) {
        if ($names.ContainsKey($asset.name)) { throw "Duplicate draft asset: $($asset.name)" }
        $names[$asset.name] = $asset
    }
    $expectedNames = @($Expected.Assets | ForEach-Object { $_.Name })
    foreach ($assetName in $names.Keys) {
        if ($expectedNames -cnotcontains $assetName) { throw "Unexpected draft asset: $assetName" }
    }
    $plan = @()
    foreach ($expectedAsset in $Expected.Assets) {
        if (!$names.ContainsKey($expectedAsset.Name)) {
            $plan += @{ Asset = $expectedAsset; Action = 'upload'; Clobber = $false }
        } else {
            $have = $names[$expectedAsset.Name]
            if ($have.state -ceq 'uploaded' -and $have.digest -ceq "sha256:$($expectedAsset.Sha256)") {
                $plan += @{ Asset = $expectedAsset; Action = 'verified'; Clobber = $false }
            } else {
                $plan += @{ Asset = $expectedAsset; Action = 'upload'; Clobber = $true }
            }
        }
    }
    return $plan
}

function Assert-DraftExact($Release, [string]$Tag, [string]$Body, $Expected, [bool]$Draft = $true) {
    Assert-DraftMetadata $Release $Tag $Body $Draft
    if ($Release.assets.Count -ne $Expected.Assets.Count) {
        throw 'Unexpected release state: asset count'
    }
    foreach ($expectedAsset in $Expected.Assets) {
        $matches = @($Release.assets | Where-Object { $_.name -ceq $expectedAsset.Name })
        if ($matches.Count -ne 1 -or $matches[0].state -cne 'uploaded' -or
            $matches[0].digest -cne "sha256:$($expectedAsset.Sha256)") {
            throw "Release digest mismatch: $($expectedAsset.Name)"
        }
    }
}

function New-ReleaseDraft([string]$Tag, [string]$Version, [string]$NotesPath) {
    $result = Invoke-Gh @('release','create',$Tag,'--repo','github.com/chucky747/pdfxi','--draft','--verify-tag','--title',"PDFXI $Version",'--notes-file',$NotesPath)
    if ($result.ExitCode) { throw 'Draft creation status unknown; inspect before retrying' }
}

function Send-DraftAsset([string]$Tag, $Item) {
    $arguments = @('release','upload',$Tag,$Item.Asset.Path,'--repo','github.com/chucky747/pdfxi')
    if ($Item.Clobber) { $arguments += '--clobber' }
    $result = Invoke-Gh $arguments
    if ($result.ExitCode) {
        throw "Draft upload status unknown for $($Item.Asset.Name); inspect before retrying"
    }
}

function Read-PackageVersion([string]$Root) {
    $toml = Get-Content -Raw -LiteralPath (Join-Path $Root 'Cargo.toml')
    if ($toml -notmatch '(?m)^\[workspace\.package\]\s*(?:[^\[]*?)^version\s*=\s*"(\d+\.\d+\.\d+)"') {
        throw 'Missing workspace version'
    }
    return $Matches[1]
}

function Invoke-Publication {
    if ((Resolve-Path .).Path -ne (Split-Path $PSScriptRoot -Parent)) {
        throw 'Run from repository root'
    }
    if (!$Commit -or $Commit -cnotmatch '^[0-9a-f]{40}$' -or !$OutputDir -or !$Qualification -or
        $ApprovedSha256 -cnotmatch '^[0-9a-f]{64}$') {
        throw 'Explicit commit, approved SHA-256, qualification and output directory required'
    }
    $sha = Read-Git rev-parse HEAD
    if ($sha -cne $Commit) { throw 'Commit does not match HEAD' }
    $origin = Read-Git remote get-url origin
    if ($origin -cnotmatch '^https://github\.com/chucky747/pdfxi(?:\.git)?$') { throw 'Unexpected origin' }
    if ((Read-Git branch --show-current) -cne 'main') { throw 'Use main' }
    if ((Read-Git --no-optional-locks status --porcelain --untracked-files=all) -join "`n") {
        throw 'Dirty working tree'
    }
    $version = Read-PackageVersion $PWD.Path
    $tag = "v$version"
    $notesPath = Join-Path $PWD.Path "docs/releases/$version.md"
    $notes = Read-ReleaseNotes $PWD.Path $version
    $proof = Get-Content -Raw -LiteralPath $Qualification | ConvertFrom-Json
    $dir = (Resolve-Path -LiteralPath $OutputDir).Path
    $package = Assert-Payload $dir $version
    if ($package.InstallerHash -cne $ApprovedSha256) {
        throw 'Approval does not match installer'
    }
    $signature = (Get-AuthenticodeSignature -LiteralPath $package.Installer).Status.ToString()
    Assert-QualificationRecord $proof $sha $ApprovedSha256 $package.ManifestHash $signature
    "Signature=$signature installer=$($package.Name) sha256=$ApprovedSha256 manifest=$($package.ManifestHash)"
    if ($env:PDFXI_SIGN_THUMBPRINT) {
        $sig = Get-AuthenticodeSignature -LiteralPath $package.Installer
        if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Thumbprint -ne $env:PDFXI_SIGN_THUMBPRINT) {
            throw 'Signature mismatch'
        }
    } elseif ($signature -cne 'NotSigned') {
        throw 'Unexpected signature on unsigned build'
    }
    Assert-Tag $tag $sha
    & cargo xtask verify
    if ($LASTEXITCODE) { throw 'Project verification failed' }
    & cargo xtask goal-verify --all
    if ($LASTEXITCODE) { throw 'Full release verification failed' }
    Assert-PushAccess
    $release = Read-ReleaseRecord $tag
    if ($null -ne $release -and !$release.isDraft) {
        throw 'Release already published; never retry or overwrite'
    }
    if ($Mode -eq 'DryRun') {
        if ($null -eq $release) {
            "DRY RUN: draft missing for $tag; would create draft and upload 3 named assets; no writes"
        } else {
            Assert-DraftMetadata $release $tag $notes
            $plan = @(Get-DraftPlan $release $package)
            $summary = @($plan | ForEach-Object { "$($_.Asset.Name):$($_.Action)" }) -join ','
            "DRY RUN: draft id=$($release.databaseId) plan=$summary; no writes"
        }
        return
    }
    if ($Mode -eq 'Draft') {
        if ($null -eq $release) {
            New-ReleaseDraft $tag $version $notesPath
            $release = Read-ReleaseRecord $tag
            if ($null -eq $release) { throw 'Draft creation status unknown; inspect before retrying' }
        }
        Assert-DraftMetadata $release $tag $notes
        foreach ($item in @(Get-DraftPlan $release $package)) {
            if ($item.Action -eq 'upload') {
                $current = Read-ReleaseRecord $tag
                if ($null -eq $current -or !$current.isDraft) {
                    throw 'Draft changed before upload; inspect before retrying'
                }
                Assert-DraftMetadata $current $tag $notes
                Send-DraftAsset $tag $item
            }
        }
        $final = Read-ReleaseRecord $tag
        if ($null -eq $final) { throw 'Draft disappeared; inspect before retrying' }
        Assert-DraftExact $final $tag $notes $package
        "DRAFT VERIFIED tag=$tag id=$($final.databaseId) assets=3"
        return
    }
    if ($null -eq $release) { throw 'No matching release draft' }
    Assert-DraftExact $release $tag $notes $package
    $scratch = Join-Path ([IO.Path]::GetTempPath()) ('pdfxi-publish-' + [guid]::NewGuid())
    $null = New-Item -ItemType Directory -Path $scratch
    try {
        foreach ($asset in $package.Assets) {
            $result = Invoke-Gh @('release','download',$tag,'--repo','github.com/chucky747/pdfxi','--pattern',$asset.Name,'--dir',$scratch)
            $downloaded = Join-Path $scratch $asset.Name
            if ($result.ExitCode -or !(Test-Path -LiteralPath $downloaded -PathType Leaf) -or
                (Get-FileHash -LiteralPath $downloaded).Hash.ToLowerInvariant() -cne $asset.Sha256) {
                throw "Draft download mismatch: $($asset.Name)"
            }
        }
    } finally {
        Remove-Item -LiteralPath $scratch -Recurse -Force -ErrorAction SilentlyContinue
    }
    Assert-Tag $tag $sha
    $before = Read-ReleaseRecord $tag
    $sourceDirty = ((Read-Git status --porcelain --untracked-files=all) -join "`n")
    if ($null -eq $before -or (Read-Git rev-parse HEAD) -cne $sha -or $sourceDirty) {
        throw 'Source or draft changed'
    }
    Assert-DraftExact $before $tag $notes $package
    if ($before.databaseId -ne $release.databaseId) { throw 'Source or draft changed' }
    $result = Invoke-Gh @('api','--hostname','github.com','--method','PATCH',"repos/chucky747/pdfxi/releases/$($before.databaseId)",'-F','draft=false','--silent')
    if ($result.ExitCode) { throw 'Publication status unknown; inspect before retrying' }
    $public = Read-ReleaseRecord $tag
    if ($null -eq $public -or $public.isDraft -or $public.isPrerelease -or
        $public.databaseId -ne $before.databaseId -or
        $public.url -cne "https://github.com/chucky747/pdfxi/releases/tag/$tag") {
        throw 'Published release identity mismatch'
    }
    Assert-DraftExact $public $tag $notes $package $false
    $public.url
}

if ($MyInvocation.InvocationName -eq '.') { return }
. "$PSScriptRoot/env.ps1" -Lane integrator | Out-Null
Invoke-Publication
