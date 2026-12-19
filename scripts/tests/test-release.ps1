# Run from the repository root with Windows PowerShell 5.1.
$ErrorActionPreference = 'Stop'
function Reject([scriptblock]$Action, [string]$Reason) {
    try { & $Action } catch {
        if ($_.Exception.Message -notmatch $Reason) { throw }
        "PASS rejected $Reason"
        return
    }
    throw "Expected rejection: $Reason"
}
$iss = Get-Content installer/pdfxi.iss -Raw
if ($iss -match 'Type:\s*(filesandordirs|files);.*\{app\}' -or
    $iss -notmatch 'PrivilegesRequired=lowest') { throw 'Unsafe uninstall or privileges' }
. ./scripts/release.ps1
$sha = '1' * 40
$digest = '2' * 64
$proof = @{
    commit=$sha; installer=$digest; skips=0; fuzz='PASS'
    windows='PASS'; ci='PASS'; legal='PASS'; reproducible='PASS'; review='ACCEPT'
}
Assert-Qualification $proof $sha $digest
foreach ($key in $proof.Keys) {
    $invalid = $proof.Clone()
    $invalid.Remove($key)
    Reject { Assert-Qualification $invalid $sha $digest } 'qualification'
}
Reject { Assert-Qualification $proof ('3'*40) $digest } 'qualification'
Reject { Assert-Qualification $proof $sha ('4'*64) } 'qualification'
$proof.skips = 1
Reject { Assert-Qualification $proof $sha $digest } 'qualification'
# Fake the CLI in this process only. No calls to a live release.
function gh.exe {
    if ($args[0] -ne 'release' -or $args[1] -ne 'view') { throw 'Unexpected write' }
    $global:LASTEXITCODE = 0
    if ($rawResponse) { return $rawResponse }
    $fake | ConvertTo-Json -Compress -Depth 5
}
$rawResponse = $null
$expected = @{'setup.exe'=$digest;'manifest.json'=('3'*64)}
$fake = @{
    tagName='v1'; databaseId=10; body='notes'; isDraft=$true; isPrerelease=$false
    assets=@(@{name='setup.exe';state='uploaded';digest="sha256:$digest"},@{name='manifest.json';state='uploaded';digest="sha256:$($expected['manifest.json'])"})
}
$null = Read-DraftState 'v1' $expected 'notes' $true
$valid = $fake | ConvertTo-Json -Depth 5 -Compress
foreach ($status in 'starter','failed',$null,@('uploaded')) {
    $invalid = $valid | ConvertFrom-Json
    $invalid.assets[0].state = $status
    $rawResponse = $invalid | ConvertTo-Json -Depth 6 -Compress
    Reject { Read-DraftState 'v1' $expected 'notes' $true | Out-Null } 'asset metadata'
}
$rawResponse = $null
foreach ($field in @{
    isPrerelease=@(0,'false',$null,@($false))
    databaseId=@(0,-1,1.5,'10','0010',$true,$null,@(10))
    tagName=@(@('v1'),'')
    body=@($null,@('notes'))
    assets=@($null,'invalid',@{Count=2})
}.GetEnumerator()) {
    foreach ($value in $field.Value) {
        $invalid = $fake.Clone()
        $invalid[$field.Key] = $value
        $rawResponse = $invalid | ConvertTo-Json -Depth 6 -Compress
        Reject { Read-DraftState 'v1' $expected 'notes' $true | Out-Null } 'Unexpected release state'
    }
}
foreach ($rawResponse in "[$valid]",'null','{bad json',"$valid`n$valid") {
    Reject { Read-DraftState 'v1' $expected 'notes' $true | Out-Null } 'Unexpected release state'
}
foreach ($property in 'name','digest') {
    foreach ($kind in 'null','array','number','object','empty') {
        $invalid = $valid | ConvertFrom-Json
        $asset = $invalid.assets[0]
        switch ($kind) {
            'null' { $asset.$property = $null }
            'array' { $asset.$property = @($asset.$property) }
            'number' { $asset.$property = 42 }
            'object' { $asset.$property = @{value='wrong'} }
            'empty' { $asset.$property = '' }
        }
        $rawResponse = $invalid | ConvertTo-Json -Depth 6 -Compress
        Reject { Read-DraftState 'v1' $expected 'notes' $true | Out-Null } 'asset metadata'
    }
}
$rawResponse = $null
$fake.isDraft = $false
Reject { Read-DraftState 'v1' $expected 'notes' $true } 'release state'
$fake.isDraft = $true
$fake.assets[0].digest = 'sha256:' + ('0'*64)
Reject { Read-DraftState 'v1' $expected 'notes' $true } 'digest mismatch'
$fake.assets = @($fake.assets[1])
Reject { Read-DraftState 'v1' $expected 'notes' $true } 'asset count'
Remove-Item Function:gh.exe
$good = @{
    Origin='https://github.com/chucky747/pdfxi.git'; Branch='main'; Dirty=$false
    Collision=$false; Compiler='6'; Access='authenticated'; RemoteOK=$true
}
Assert-Preflight @good
foreach ($case in @(
    @{Key='Origin'; Value='https://github.com/other/pdfxi'; Error='origin'},
    @{Key='Branch'; Value='other'; Error='main'},
    @{Key='Dirty'; Value=$true; Error='dirty'},
    @{Key='Collision'; Value=$true; Error='collision'},
    @{Key='Compiler'; Value=''; Error='compiler'},
    @{Key='Access'; Value='unknown'; Error='authentication'},
    @{Key='RemoteOK'; Value=$false; Error='network'}
)) {
    $bad = $good.Clone()
    $bad[$case.Key] = $case.Value
    Reject { Assert-Preflight @bad } $case.Error
}
$temp = Join-Path ([IO.Path]::GetTempPath()) ('pdfxi-test-' + [guid]::NewGuid())
try {
    $null = mkdir $temp
    Set-Content "$temp/keep.txt" 'preserve'
    function FailPackage([string[]]$Options, [string]$Message) {
        $result = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/package.ps1 @Options
        if (!$LASTEXITCODE -or "$result" -notmatch $Message) { throw "$Message expected: $result" }
        "PASS rejected $Message"
    }
    FailPackage @('-InstallerOnly','-OutputDir',$temp) 'fresh'
    FailPackage @('-ReleaseCheck','-PdfiumDir',$temp) 'DLL missing'
    if ((gc "$temp/keep.txt") -ne 'preserve') { throw 'stale output modified' }
    $stage = Join-Path $temp staging
    $null = mkdir $stage
    $null = New-Item -ItemType Directory "$temp/scripts","$temp/docs/releases","$stage/pdfium-licenses"
    Reject { Read-ReleaseNotes $temp '1.2.3' } 'Missing release notes'
    foreach ($badNotes in '', '# PDFXI 1.2.3 release notes', "# PDFXI 1.2.30 release notes`nWrong patch") {
        Set-Content "$temp/docs/releases/1.2.3.md" $badNotes
        Reject { Read-ReleaseNotes $temp '1.2.3' } 'Invalid release notes'
    }
    foreach ($name in 'pdfxi.exe','pdfxi-ui.exe') {
        Set-Content "$stage/$name" 'fixture'
    }
    foreach ($src in 'NOTICE','LICENSE','docs/THIRD_PARTY.md','README.md','deny.toml') {
        Copy-Item $src "$temp/$src"
        Copy-Item $src $stage
    }
    $cache = if ($env:PDFIUM_DIR) { $env:PDFIUM_DIR } else { "$env:LOCALAPPDATA/pdfxi/pdfium" }
    Copy-Item "$cache/bin/pdfium.dll" $stage
    Copy-Item "$cache/LICENSE" "$stage/pdfium-licenses/LICENSE.txt"
    Copy-Item "$cache/licenses/*" "$stage/pdfium-licenses/"
    Set-Content "$temp/Cargo.lock" "[[package]]`nname = `"fixture`"`nversion = `"1.2.3`""
    $entries = foreach ($item in Get-ChildItem $stage -Recurse -File) {
        @{path=$item.FullName.Substring($stage.Length+1);sha256=(Get-FileHash $item.FullName).Hash}
    }
    $materials = @{
        package='pdfxi-setup';version='1.2.3';files=$entries
        cargo_lock_sha256=(Get-FileHash "$temp/Cargo.lock").Hash;crates=@('fixture@1.2.3')
        pdfium=@{tag='chromium/8165';dll='pdfium.dll';licences='pdfium-licenses\';sha256=(Get-FileHash "$stage/pdfium.dll").Hash}
    }
    Assert-ReleaseMaterials $temp $stage $materials
    Move-Item "$stage/pdfium.dll" "$temp/saved-dll"
    Set-Content "$stage/pdfium.dll" 'wrong build'
    Reject { Assert-ReleaseMaterials $temp $stage $materials } 'DLL digest'
    Move-Item "$temp/saved-dll" "$stage/pdfium.dll" -Force
    Set-Content "$stage/pdfium-licenses/extra.txt" 'unexpected'
    Reject { Assert-ReleaseMaterials $temp $stage $materials } 'license inventory'
    Remove-Item "$stage/pdfium-licenses/extra.txt"
    foreach ($leaf in 'NOTICE','LICENSE','THIRD_PARTY.md','pdfium-licenses/LICENSE.txt','pdfium-licenses/zlib.txt') {
        Move-Item "$stage/$leaf" "$temp/saved"
        Reject { Assert-ReleaseMaterials $temp $stage $materials } 'release material|license inventory'
        Set-Content "$stage/$leaf" 'modified'
        Reject { Assert-ReleaseMaterials $temp $stage $materials } 'release material|license inventory'
        Move-Item "$temp/saved" "$stage/$leaf" -Force
    }
    foreach ($key in 'tag','sha256','dll','licences') {
        $original = $materials.pdfium[$key]
        $materials.pdfium[$key]='wrong'
        Reject { Assert-ReleaseMaterials $temp $stage $materials } 'PDFium pin'
        $materials.pdfium[$key]=$original
    }
    $bad = $materials.Clone()
    $bad.crates=@('fixture@9.9.9')
    Reject { Assert-ReleaseMaterials $temp $stage $bad } 'crate inventory'
    $bad = $materials.Clone()
    $bad.cargo_lock_sha256='0'*64
    Reject { Assert-ReleaseMaterials $temp $stage $bad } 'lock digest'
    $materials |
        ConvertTo-Json -Depth 4 | Set-Content "$stage/manifest.json"
    Copy-Item "$stage/manifest.json" $temp
    Assert-Payload $temp '1.2.3' $temp
    # Drive the unmodified entry point in a disposable fixture. Only the
    # compiler probe and build tools are simulated here; test real packaging
    # separately below. No Git checkout, user credentials or network required.
    Copy-Item scripts/release.ps1 "$temp/scripts/"
    Set-Content "$temp/Cargo.toml" "[workspace.package]`nversion = `"1.2.3`""
    # gh emits UTF-8 even when Windows PowerShell defaults to an OEM code page.
    $fake.body = "# PDFXI 1.2.3 release notes`n`nnotes $([char]0x2014) caf$([char]0xe9)"
    Set-Content "$temp/docs/releases/1.2.3.md" $fake.body -Encoding UTF8
    Set-Content "$temp/scripts/package.ps1" 'if ("$args" -ne "-ReleaseCheck") { exit 91 }; exit 0'
    $setup = 'pdfxi-setup-1.2.3-windows-x86_64.exe'
    Set-Content "$temp/$setup" 'synthetic installer'
    $digest = (Get-FileHash "$temp/$setup").Hash.ToLowerInvariant()
    Set-Content "$temp/$setup.sha256" "$digest  $setup"
    $proof.skips = 0
    $proof.installer = $digest
    $proof | ConvertTo-Json | Set-Content "$temp/proof.json"
    $assets = foreach ($file in $setup,"$setup.sha256",'manifest.json') {
        @{name=$file;state='uploaded';digest="sha256:$((Get-FileHash "$temp/$file").Hash.ToLowerInvariant())"}
    }
    $fake.assets = $assets
    $fake.tagName = 'v1.2.3'
    $fake | ConvertTo-Json -Depth 5 | Set-Content "$temp/draft.json" -Encoding UTF8
    @'
param($Lane)
[Console]::OutputEncoding = [Text.Encoding]::GetEncoding(437)
$env:PATH = "$PWD;$PSHOME"
if ((Get-Command gh.exe -CommandType Application).Source -ne "$PWD\gh.exe") { throw 'fake CLI unavailable' }
function Invoke-RestMethod { throw 'unexpected HTTP' }
function rustc { $global:LASTEXITCODE=0; 'host: x86_64-pc-windows-gnu' }
function cargo {
    if ("$args" -notin '-V','xtask goal-verify --all') { throw 'unexpected cargo' }
    $global:LASTEXITCODE=0
}
function git {
    $global:LASTEXITCODE=0
    $ref = '1'*40
    switch ("$args") {
        'rev-parse HEAD' { $ref }
        'remote get-url origin' { 'https://github.com/chucky747/pdfxi.git' }
        'branch --show-current' { 'main' }
        '--no-optional-locks status --porcelain --untracked-files=all' {}
        'status --porcelain --untracked-files=all' {}
        'tag --list v1.2.3' {}
        'ls-remote --refs origin refs/heads/main refs/tags/*' { "$ref`trefs/heads/main" }
        'ls-remote origin refs/heads/main refs/tags/v1.2.3 refs/tags/v1.2.3^{}' {
            "$ref`trefs/heads/main"
            if ((gc scenario) -eq 'wrong-tag') { $ref = '0'*40 }
            "$ref`trefs/tags/v1.2.3^{}"
        }
        'rev-parse refs/tags/v1.2.3^{commit}' { $ref }
        default { throw "unexpected git: $args" }
    }
}
'@ | Set-Content "$temp/scripts/env.ps1"
    # An actual executable exercises the production Get-Command check and
    # native exit codes. Unexpected calls leave an audit marker before failing.
    $source = @'
using System;
using System.IO;
class FakeCli {
    static int Main(string[] args) {
        if (Path.GetFileName(Environment.GetCommandLineArgs()[0]).Equals("iscc.exe", StringComparison.OrdinalIgnoreCase)) {
            if (args.Length == 1 && args[0] == "/?") Console.WriteLine("Inno Setup 6 Command-Line Compiler");
            return 0; // deliberately skip creating setup
        }
        string scenario = File.ReadAllText("scenario").Trim();
        string cmd = String.Join(" ", args);
        File.AppendAllText("calls", cmd + Environment.NewLine);
        if (cmd == "api --hostname github.com --method GET repos/chucky747/pdfxi --jq .permissions.push") {
            Console.WriteLine(scenario == "denied" ? "false" : "true");
        } else if (cmd == "api --hostname github.com --method GET --paginate repos/chucky747/pdfxi/releases?per_page=100 --jq .[].tag_name") {
            if (scenario == "offline") return 44;
            if (scenario != "dry") Console.WriteLine("v1.2.3");
        } else if (cmd == "release view v1.2.3 --repo github.com/chucky747/pdfxi --json databaseId,tagName,isDraft,isPrerelease,body,assets,url") {
            bool changed = scenario == "changed" && File.Exists("viewed");
            if (scenario == "changed") File.WriteAllText("viewed","1");
            Console.OutputEncoding = new System.Text.UTF8Encoding(false);
            Console.WriteLine(File.ReadAllText(changed || File.Exists("published") ? "public.json" : "draft.json"));
        } else if ((scenario == "lost-response" || scenario.StartsWith("post-")) && !File.Exists("published") &&
                   cmd == "api --hostname github.com --method PATCH repos/chucky747/pdfxi/releases/10 -F draft=false --silent") {
            File.WriteAllText("published","10");
            return scenario == "lost-response" ? 45 : 0;
        } else if (args.Length == 9 && cmd.StartsWith("release download v1.2.3 --repo github.com/chucky747/pdfxi --pattern ") && args[7] == "--dir") {
            string file = args[6];
            if (Path.GetFileName(file) != file || !Path.GetFileName(args[8]).StartsWith("pdfxi-draft-")) return 48;
            string path = Path.Combine(args[8],file);
            if (scenario == "corrupt") File.WriteAllText(path,"corrupt");
            else File.Copy(file,path);
        } else {
            File.AppendAllText("unexpected", cmd + Environment.NewLine);
            return 90;
        }
        return 0;
    }
}
'@
    Add-Type -TypeDefinition $source -OutputAssembly "$temp/gh.exe" -OutputType ConsoleApplication
    Copy-Item "$temp/gh.exe" "$temp/iscc.exe"
    $publicUrl = 'https://github.com/chucky747/pdfxi/releases/tag/v1.2.3'
    function Exercise([string]$Scenario,[string]$Expected,[int]$Count) {
        Set-Content "$temp/scenario" $Scenario -Encoding ascii
        Set-Content "$temp/calls" '' -NoNewline
        $opts = @()
        if ($Scenario -ne 'dry') {
            $opts = @('-Publish','-Commit',$sha,'-OutputDir',$temp,'-Qualification',"$temp/proof.json",'-ApprovedSha256',$digest)
        }
        $lines = & { $ErrorActionPreference='Continue'
            & "$PSHOME/powershell.exe" -NoProfile -ExecutionPolicy Bypass -File scripts/release.ps1 @opts 2>&1 | ForEach-Object { $_.ToString() }
        }
        $code = $LASTEXITCODE
        $calls = @(Get-Content "$temp/calls")
        $writes = @($calls | Where-Object { $_ -match ' --method PATCH ' }).Count
        $post = $Scenario -like 'post-*'
        if ($post) {
            $downloaded = @($calls | Where-Object { $_ -like 'release download *' } |
                ForEach-Object { ($_ -split ' ')[6] })
            if ($calls[7] -notlike 'api * --method PATCH *' -or $calls[8] -notlike 'release view *' -or
                (Compare-Object $assets.name $downloaded -CaseSensitive) -or
                ($lines -ccontains $publicUrl) -ne ($Scenario -eq 'post-ok')) {
                throw "Incorrect promotion sequence or URL: $Scenario $calls $lines"
            }
        }
        if ((Test-Path "$temp/unexpected") -or $calls.Count -ne $Count -or
            $writes -ne [int]($post -or $Scenario -eq 'lost-response') -or
            ($code -eq 0) -ne ($Scenario -in 'dry','post-ok') -or "$lines" -notmatch $Expected) {
            throw "scenario=$Scenario code=$code calls=$calls output=$lines"
        }
        "PASS entry $Scenario exit=$code reads=$($Count-$writes) simulatedWrites=$writes"
    }
    Push-Location $temp
    try {
        Exercise dry 'DRY RUN' 2
        Exercise denied 'write access missing' 1
        Exercise offline 'network check failed' 2
        Exercise wrong-tag 'peeled annotated tag' 2
        Move-Item docs/releases/1.2.3.md saved-notes
        Exercise missing-notes 'Missing release notes' 2
        Set-Content docs/releases/1.2.3.md "# PDFXI 1.2.4 release notes`nWrong version"
        Exercise wrong-notes 'Invalid release notes' 2
        Move-Item saved-notes docs/releases/1.2.3.md -Force
        $partial = $fake.Clone()
        $partial.assets = @($assets[0],$assets[1])
        $partial | ConvertTo-Json -Depth 5 | Set-Content draft.json -Encoding UTF8
        Exercise partial 'Unexpected release state' 3
        foreach ($fault in 'numeric-flag','string-id','zero-id','array-name','array-digest','short-digest','null-asset','null-digest','starter') {
            $bad = $fake | ConvertTo-Json -Depth 5 | ConvertFrom-Json
            $reason = 'asset metadata'
            switch ($fault) {
                'numeric-flag' { $bad.isPrerelease=0; $reason='Unexpected release state' }
                'string-id' { $bad.databaseId='10'; $reason='Unexpected release state' }
                'zero-id' { $bad.databaseId=0; $reason='Unexpected release state' }
                'array-name' { $bad.assets[0].name=@($setup) }
                'array-digest' { $bad.assets[0].digest=@("sha256:$digest") }
                'short-digest' { $bad.assets[0].digest='sha256:123' }
                'null-asset' { $bad.assets[0]=$null }
                'null-digest' { $bad.assets[0].digest=$null }
                'starter' { $bad.assets[0].state='starter' }
            }
            $bad | ConvertTo-Json -Depth 6 | Set-Content draft.json -Encoding UTF8
            Exercise "malformed-$fault" $reason 3
        }
        $fake | ConvertTo-Json -Depth 5 | Set-Content draft.json -Encoding UTF8
        Exercise corrupt 'Draft download mismatch' 4
        # Simulate another actor publishing between the initial draft read
        # and the final check, after all three successful downloads.
        $fake.isDraft = $false
        $fake | ConvertTo-Json -Depth 5 | Set-Content "$temp/public.json" -Encoding UTF8
        Exercise changed 'Unexpected release state' 7
        Exercise lost-response 'Publication status unknown' 8
        if ((Get-Content published -Raw) -ne '10') { throw 'Missing simulated publication' }
        Exercise retry-published 'Unexpected release state' 3
        # Each case starts with the same intact draft. Only the response to
        # the read AFTER the exact promotion request changes.
        $fake.url = $publicUrl
        foreach ($case in 'ok','id','url','tag','draft','prerelease','notes','missing','extra','duplicate','digest',
                           'id-type','flag-type','url-type','digest-type','starter') {
            Remove-Item -LiteralPath published
            $response = $fake | ConvertTo-Json -Depth 5 | ConvertFrom-Json
            $reason = 'Unexpected release state'
            switch ($case) {
                'ok' { $reason = [regex]::Escape($publicUrl) }
                'starter' { $response.assets[0].state='starter'; $reason='asset metadata' }
                'id-type' { $response.databaseId='10' }
                'flag-type' { $response.isPrerelease=0 }
                'url-type' { $response.url=@($publicUrl) }
                'digest-type' { $response.assets[0].digest=@("sha256:$digest"); $reason='asset metadata' }
                'id' { $response.databaseId = 11; $reason = 'Published release identity mismatch' }
                'url' { $response.url += '-other'; $reason = 'Published release identity mismatch' }
                'tag' { $response.tagName = 'v1.2.4' }
                'draft' { $response.isDraft = $true }
                'prerelease' { $response.isPrerelease = $true }
                'notes' { $response.body = 'different notes' }
                'missing' { $response.assets = $response.assets[0..1] }
                'extra' { $response.assets += @{name='unexpected.txt';digest="sha256:$digest"} }
                'duplicate' { $response.assets[1] = $response.assets[0]; $reason = 'Release digest mismatch' }
                'digest' { $response.assets[2].digest = 'sha256:' + ('0'*64); $reason = 'Release digest mismatch' }
            }
            $response | ConvertTo-Json -Depth 5 | Set-Content public.json -Encoding UTF8
            Exercise "post-$case" $reason 9
        }
    } finally { Pop-Location }
    $oldIscc = $env:ISCC_PATH
    $oldThumb = $env:PDFXI_SIGN_THUMBPRINT
    try {
        $env:ISCC_PATH = "$temp/iscc.exe"
        $env:PDFXI_SIGN_THUMBPRINT = '0'*40
        FailPackage @('-InstallerOnly','-OutputDir',"$temp/sign") 'code-signing certificate not found'
        $env:PDFXI_SIGN_THUMBPRINT = $null
        FailPackage @('-InstallerOnly','-OutputDir',"$temp/skip") 'ISCC reported success but .*missing'
    } finally {
        $env:ISCC_PATH = $oldIscc
        $env:PDFXI_SIGN_THUMBPRINT = $oldThumb
    }
    Set-Content "$stage/pdfxi.exe" 'changed'
    Reject { Assert-Payload $temp '1.2.3' } 'Payload mismatch'
} finally {
    if (Test-Path $temp) { Remove-Item -LiteralPath $temp -Recurse -Force }
}
