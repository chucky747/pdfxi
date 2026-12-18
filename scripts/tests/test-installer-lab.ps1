# Windows PowerShell: synthetic files only. Never run a setup program.
$ErrorActionPreference = 'Stop'
$iss = Get-Content -Raw (Join-Path $PSScriptRoot '..\..\installer\pdfxi.iss')
if ($iss -notmatch 'Type:\s*dirifempty;\s*Name:\s*"\{app\}"' -or
    $iss -match 'Type:\s*(files|filesandordirs);\s*Name:\s*"\{app\}"') {
    throw 'Installer uninstall directory rule is not safe'
}
'PASS safe uninstall directory rule'
$lab = Join-Path $PSScriptRoot '..\installer-lab.ps1'
$root = Join-Path ([IO.Path]::GetTempPath()) ("pdfxi-lab-" + [guid]::NewGuid())
function Refuse([scriptblock]$Action, [string]$Pattern) {
    try { & $Action } catch {
        if ($_.Exception.Message -notmatch $Pattern) { throw }
        "PASS refused $Pattern"
        return
    }
    throw "Accepted $Pattern"
}
try {
    $null = New-Item -ItemType Directory $root
    $name = 'pdfxi-setup-1.2.3-windows-x86_64.exe'
    Set-Content "$root/$name" 'not executable'
    Set-Content "$root/manifest.json" '{"version":"1.2.3","package":"pdfxi-setup","host":"windows/x86_64"}'
    Set-Content "$root/private.txt" 'never transfer'
    $h = (Get-FileHash "$root/$name").Hash
    $options = @{
        Candidate=$root; InstallerHash=$h
        ManifestHash=(Get-FileHash "$root/manifest.json").Hash
    }
    Set-Content "$root/$name.sha256" "$h  wrong.exe"
    Refuse { & $lab @options } 'sidecar'
    Set-Content "$root/$name.sha256" "$h  $name"
    & $lab @options -PrepareDirectory "$root/guest"
    if ((Get-ChildItem "$root/guest" -Force).Count -ne 4 -or (Test-Path "$root/guest/private.txt")) {
        throw 'Unexpected transfer contents'
    }
    'PASS exact guest allowlist'
    Refuse { & $lab @options -PrepareDirectory "$root/guest" } 'fresh'
    # Only load the read-only functions. No registry, real desktop or installed
    # program is consulted. The shortcuts below are real .lnk files in temp.
    . $lab @options
    $app = "$root\Programs\PDFXI"
    $desktop = "$root\Desktop"
    $menu = "$root\Menu\PDFXI"
    $null = New-Item -ItemType Directory $app,$desktop,$menu,"$app\docs"
    $files = foreach ($leaf in 'pdfxi-ui.exe','pdfxi.exe','pdfium.dll','docs\user-guide.html') {
        Set-Content "$app\$leaf" "test bytes $leaf"
        @{path=$leaf;sha256=(Get-FileHash "$app\$leaf").Hash}
    }
    $metadata = @{version='1.2.3';files=$files}
    $metadata | ConvertTo-Json -Depth 4 | Set-Content "$app\manifest.json"
    $manifestPin = (Get-FileHash "$app\manifest.json").Hash
    $viewer = "$app\pdfxi-ui.exe"
    $unins = "$app\unins000.exe"
    Set-Content $unins 'synthetic'
    $shell = New-Object -ComObject WScript.Shell
    function Make-Link($Path,$Target) {
        $link = $shell.CreateShortcut($Path)
        $link.TargetPath = $Target
        $link.Save()
    }
    Make-Link "$desktop\PDFXI.lnk" $viewer
    Make-Link "$menu\PDFXI.lnk" $viewer
    Make-Link "$menu\Uninstall PDFXI.lnk" $unins
    $entry = @{
        PSChildName='{4C1F0A46-8E5B-4D2A-9C77-2B6A1E9F3D10}_is1'
        DisplayName='PDFXI';DisplayVersion='1.2.3';UninstallString="`"$unins`""
    }
    $state = @{
        App=$app; Desktop=$desktop; Menu=$menu; Registrations=@($entry)
        Manifest=$metadata; Pin=$manifestPin
        Documents="$root\Documents"; Settings="$root\settings.toml"
    }
    $null = New-Item -ItemType Directory $state.Documents
    $preserved = @("$app\keep.pdf","$root\Documents\original.pdf","$root\Documents\edited.pdf",$state.Settings)
    foreach ($p in $preserved) { Set-Content $p "fixture $p" }
    $baseline = Get-PreservationHash $app $state.Documents $state.Settings
    Assert-Lifecycle @state -Phase Installed
    Assert-Lifecycle @state -Phase Upgraded -PreservedHash $baseline
    'PASS synthetic install and upgrade'
    # Inject only the shell operation. Never start a process from the fixture.
    $running = @{
        Id=121; Started=638000000000000000L; Path=$viewer; FileVersion='1.2.3'
        ProductVersion='1.2.3'; Session=7; Window=42; Exited=$false
        Pdfium=@("$app\pdfium.dll")
    }
    $launch = {
        param($Shortcut)
        if ($Shortcut -ne "$desktop\PDFXI.lnk") { throw 'Not the desktop shortcut' }
        $running
    }
    $receipt = Start-LabShortcut $state @() $launch
    Assert-RunningViewer $state $receipt $running 7
    'PASS shortcut launch and matching viewer, versions and PDFium'
    Refuse { Start-LabShortcut $state @($running) $launch } 'already running'
    Refuse { Start-LabShortcut $state @() { $null } } 'launch identity'
    Make-Link "$desktop\PDFXI.lnk" $unins
    Refuse { Start-LabShortcut $state @() { throw 'unexpected launch' } } 'shortcut target'
    Make-Link "$desktop\PDFXI.lnk" $viewer
    foreach ($case in @(
        @{Field='Id';Value=122;Why='identity'},
        @{Field='Started';Value=638000000000000001L;Why='identity'},
        @{Field='Session';Value=8;Why='session'},
        @{Field='Exited';Value=$true;Why='exited'},
        @{Field='Window';Value=0;Why='window'},
        @{Field='Path';Value="$root\other\pdfxi-ui.exe";Why='executable'},
        @{Field='FileVersion';Value='1.2.2';Why='viewer version'},
        @{Field='ProductVersion';Value='1.2.4';Why='viewer version'},
        @{Field='Pdfium';Value=@();Why='PDFium'},
        @{Field='Pdfium';Value=@("$root\pdfium.dll");Why='PDFium'},
        @{Field='Pdfium';Value=@("$app\pdfium.dll","$root\pdfium.dll");Why='PDFium'}
    )) {
        $bad = $running.Clone()
        $bad[$case.Field] = $case.Value
        Refuse { Assert-RunningViewer $state $receipt $bad 7 } $case.Why
    }
    Refuse { Assert-RunningViewer $state 'invalid' $running 7 } 'identity'
    Refuse { Assert-Lifecycle @state -Phase Upgraded } 'baseline'
    $state.Registrations = @()
    Refuse { Assert-Lifecycle @state -Phase Installed } 'registration'
    $state.Registrations = @($entry,$entry)
    Refuse { Assert-Lifecycle @state -Phase Installed } 'registration'
    $state.Registrations = @($entry)
    $entry.PSChildName='other-app'
    Refuse { Assert-Lifecycle @state -Phase Installed } 'registration'
    $entry.PSChildName='{4C1F0A46-8E5B-4D2A-9C77-2B6A1E9F3D10}_is1'
    $entry.DisplayVersion='1.2.2'
    Refuse { Assert-Lifecycle @state -Phase Installed } 'version'
    $entry.DisplayVersion='1.2.3'
    $entry.UninstallString = 'wrong.exe'
    Refuse { Assert-Lifecycle @state -Phase Installed } 'uninstaller'
    $entry.UninstallString = "`"$unins`""
    Make-Link "$desktop\PDFXI.lnk" $unins
    Refuse { Assert-Lifecycle @state -Phase Installed } 'shortcut target'
    Make-Link "$desktop\PDFXI.lnk" $viewer
    Make-Link "$menu\Uninstall PDFXI.lnk" $viewer
    Refuse { Assert-Lifecycle @state -Phase Installed } 'shortcut target'
    Make-Link "$menu\Uninstall PDFXI.lnk" $unins
    Copy-Item "$desktop\PDFXI.lnk" "$desktop\PDFXI (2).lnk"
    Refuse { Assert-Lifecycle @state -Phase Installed } 'shortcut count'
    Remove-Item "$desktop\PDFXI (2).lnk"
    Set-Content "$app\pdfium.dll" 'modified'
    Refuse { Assert-Lifecycle @state -Phase Installed } 'payload'
    Set-Content "$app\pdfium.dll" 'test bytes pdfium.dll'
    Move-Item "$app\manifest.json" "$root\saved-manifest"
    Refuse { Assert-Lifecycle @state -Phase Installed } 'installed manifest'
    Move-Item "$root\saved-manifest" "$app\manifest.json"
    $metadata.files += @{path='..\private.txt';sha256='0'*64}
    Refuse { Assert-Lifecycle @state -Phase Installed } 'invalid payload path'
    $metadata.files=$files
    foreach ($p in $preserved) {
        Set-Content $p 'modified'
        Refuse { Assert-Lifecycle @state -Phase Upgraded -PreservedHash $baseline } 'preservation'
        Set-Content $p "fixture $p"
    }
    Refuse { Assert-Lifecycle @state -Phase Uninstalled -PreservedHash $baseline } 'registration'
    $state.Registrations=@()
    Refuse { Assert-Lifecycle @state -Phase Uninstalled -PreservedHash $baseline } 'shortcut'
    Remove-Item "$desktop\PDFXI.lnk","$menu\PDFXI.lnk","$menu\Uninstall PDFXI.lnk"
    Refuse { Assert-Lifecycle @state -Phase Uninstalled -PreservedHash $baseline } 'residual'
    Remove-Item "$app\manifest.json",$unins
    Refuse { Assert-Lifecycle @state -Phase Uninstalled -PreservedHash $baseline } 'residual payload'
    foreach ($item in $files) { Remove-Item -LiteralPath "$app\$($item.path)" }
    Assert-Lifecycle @state -Phase Uninstalled -PreservedHash $baseline
    'PASS synthetic uninstall preserved documents and settings'
    Remove-Item "$app\keep.pdf"
    Refuse { Assert-Lifecycle @state -Phase Uninstalled -PreservedHash $baseline } 'preservation'
    Set-Content "$root/$name" 'modified'
    Refuse { & $lab @options } 'installer digest'
    Set-Content "$root/manifest.json" '{}'
    Refuse { & $lab @options } 'manifest digest'
} finally {
    if (Test-Path $root) { Remove-Item -LiteralPath $root -Recurse -Force }
}
