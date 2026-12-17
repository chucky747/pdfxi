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
        $result = & powershell.exe -NoProfile -File scripts/package.ps1 @Options
        if (!$LASTEXITCODE -or "$result" -notmatch $Message) { throw "$Message expected: $result" }
        "PASS rejected $Message"
    }
    FailPackage @('-InstallerOnly','-OutputDir',$temp) 'fresh'
    FailPackage @('-ReleaseCheck','-PdfiumDir',$temp) 'DLL missing'
    if ((gc "$temp/keep.txt") -ne 'preserve') { throw 'stale output modified' }
    $stage = Join-Path $temp staging
    $null = mkdir $stage
    $entries = foreach ($name in 'pdfxi.exe','pdfxi-ui.exe','pdfium.dll','NOTICE','LICENSE','THIRD_PARTY.md') {
        Set-Content "$stage/$name" 'fixture'
        @{path=$name;sha256=(Get-FileHash "$stage/$name").Hash}
    }
    @{package='pdfxi-setup';version='1.2.3';files=$entries} |
        ConvertTo-Json -Depth 4 | Set-Content "$stage/manifest.json"
    Copy-Item "$stage/manifest.json" $temp
    Assert-Payload $temp '1.2.3'
    Set-Content "$stage/pdfxi.exe" 'changed'
    Reject { Assert-Payload $temp '1.2.3' } 'Payload mismatch'
} finally {
    if (Test-Path $temp) { Remove-Item -LiteralPath $temp -Recurse -Force }
}
