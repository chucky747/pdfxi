<#
.SYNOPSIS
Check a frozen installer against independently recorded hashes. Never run it.
.DESCRIPTION
PrepareDirectory copies only approved inputs and this verifier to a fresh
folder. GuestCheck is an optional clean-guest prerequisite check. Host testing
on the owner's authorized Windows 11 x64 machine uses -Phase with -AuthorizedHost.
Only Launch starts the installed viewer. Use Windows PowerShell 5.1; no
downloads or installation runs in this script.
#>
[CmdletBinding(DefaultParameterSetName='Inspect')]
param(
    [Parameter(Mandatory)][string]$Candidate,
    [Parameter(Mandatory)][ValidatePattern('^[a-f0-9]{64}$')][string]$InstallerHash,
    [Parameter(Mandatory)][ValidatePattern('^[a-f0-9]{64}$')][string]$ManifestHash,
    [Parameter(ParameterSetName='Prepare',Mandatory)][string]$PrepareDirectory,
    [Parameter(ParameterSetName='Guest',Mandatory)][switch]$GuestCheck,
    [Parameter(ParameterSetName='Lifecycle',Mandatory)]
    [ValidateSet('Baseline','Installed','Upgraded','Uninstalled','Launch','Running')][string]$Phase,
    [Parameter(ParameterSetName='Lifecycle')][switch]$AuthorizedHost,
    [Parameter(ParameterSetName='Lifecycle')][string]$LaunchReceipt,
    [Parameter(ParameterSetName='Lifecycle')][string]$TestDocuments,
    [Parameter(ParameterSetName='Lifecycle')][ValidatePattern('^[a-f0-9]{64}$')][string]$PreservedHash
)
$ErrorActionPreference = 'Stop'
function Check-Inputs([string]$Folder) {
    $manifest = Join-Path $Folder 'manifest.json'
    if ((Get-FileHash -LiteralPath $manifest).Hash -ne $ManifestHash) { throw 'Manifest digest mismatch' }
    $data = Get-Content -Raw -LiteralPath $manifest | ConvertFrom-Json
    if ($data.version -isnot [string] -or $data.version -notmatch '^\d+\.\d+\.\d+$' -or
        $data.host -cne 'windows/x86_64' -or $data.package -cne 'pdfxi-setup') {
        throw 'Unexpected package identity'
    }
    $name = "pdfxi-setup-$($data.version)-windows-x86_64.exe"
    $setup = Join-Path $Folder $name
    if ((Get-FileHash -LiteralPath $setup).Hash -ne $InstallerHash) { throw 'Installer digest mismatch' }
    $line = (Get-Content -Raw -LiteralPath "$setup.sha256").TrimEnd("`r","`n")
    if ($line -ne "$InstallerHash  $name") { throw 'Invalid checksum sidecar' }
    return $name
}
$registrationKey = '{4C1F0A46-8E5B-4D2A-9C77-2B6A1E9F3D10}_is1'

function Get-PreservationHash($App,$Documents,$Settings) {
    # Fixed order and fixed-length digests bind the two documents to their
    # original locations, including a separate sentinel in the program folder.
    $hashes = foreach ($path in "$Documents\original.pdf","$Documents\edited.pdf","$App\keep.pdf",$Settings) {
        if (!(Test-Path -LiteralPath $path -PathType Leaf)) { throw 'Preservation file missing' }
        (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash
    }
    if ($hashes[0] -eq $hashes[1]) { throw 'Preservation requires distinct original and edited files' }
    $algorithm = [Security.Cryptography.SHA256]::Create()
    try {
        $bytes = [Text.Encoding]::ASCII.GetBytes(($hashes -join ''))
        return [BitConverter]::ToString($algorithm.ComputeHash($bytes)).Replace('-','')
    } finally { $algorithm.Dispose() }
}

function Assert-Lifecycle {
    param($App,$Desktop,$Menu,$Registrations,$Manifest,$Pin,$Documents,$Settings,
          [ValidateSet('Installed','Upgraded','Uninstalled')]$Phase,$PreservedHash)
    $removed = $Phase -eq 'Uninstalled'
    $viewer = Join-Path $App 'pdfxi-ui.exe'
    $uninstaller = Join-Path $App 'unins000.exe'
    if ($Phase -ne 'Installed') {
        if (!$PreservedHash) { throw 'Missing preservation baseline' }
        if ((Get-PreservationHash $App $Documents $Settings) -ne $PreservedHash) {
            throw 'Preservation digest differs from baseline'
        }
    }
    if ($removed) {
        if ($Registrations.Count) { throw 'Uninstall registration survived' }
    } else {
        if ($Registrations.Count -ne 1 -or $Registrations[0].PSChildName -ne $registrationKey -or
            $Registrations[0].DisplayName -notmatch '^PDFXI(?: \d+\.\d+\.\d+)?$') {
            throw 'Missing, wrong or duplicate registration'
        }
        $record = $Registrations[0]
        if ($record.DisplayVersion -ne $Manifest.version) { throw 'Wrong registered version' }
        if ($record.UninstallString -notin $uninstaller,"`"$uninstaller`"" -or
            !(Test-Path -LiteralPath $uninstaller -PathType Leaf)) { throw 'Invalid uninstaller' }
    }
    $links = @{
        "$Desktop\PDFXI.lnk" = $viewer
        "$Menu\PDFXI.lnk" = $viewer
        "$Menu\Uninstall PDFXI.lnk" = $uninstaller
    }
    $found = @(foreach ($folder in $Desktop,$Menu) {
        if (Test-Path -LiteralPath $folder -PathType Container) {
            Get-ChildItem -LiteralPath $folder -File -Force -Filter '*.lnk' |
                Where-Object { $_.BaseName -match '^(Uninstall )?PDFXI(?:$|[ (.-])' }
        }
    })
    if ($removed) {
        if ($found.Count) { throw 'Shortcut survived uninstall' }
    } else {
        if ($found.Count -ne $links.Count) { throw 'Wrong shortcut count' }
        $shell = New-Object -ComObject WScript.Shell
        foreach ($shortcut in $found) {
            $link = $shell.CreateShortcut($shortcut.FullName)
            if (!$links.ContainsKey($shortcut.FullName) -or $link.TargetPath -ne $links[$shortcut.FullName] -or
                $link.Arguments) { throw "Wrong shortcut target: $($shortcut.Name)" }
        }
    }
    $installedManifest = Join-Path $App 'manifest.json'
    if ($removed) {
        if ((Test-Path -LiteralPath $installedManifest) -or
            (Get-ChildItem -LiteralPath $App -Filter 'unins*' -Force -File)) { throw 'Residual installation metadata' }
    } elseif (!(Test-Path -LiteralPath $installedManifest -PathType Leaf) -or
              (Get-FileHash -LiteralPath $installedManifest).Hash -ne $Pin) {
        throw 'Installed manifest mismatch'
    }
    foreach ($required in 'pdfxi.exe','pdfxi-ui.exe','pdfium.dll') {
        if ($Manifest.files.path -notcontains $required) { throw "Incomplete payload: $required" }
    }
    foreach ($entry in $Manifest.files) {
        if ($entry.path -isnot [string] -or $entry.path -match '(^[\\/]|:|(^|[\\/])\.\.?([\\/]|$))') {
            throw 'Invalid payload path'
        }
        $path = Join-Path $App $entry.path
        if ($removed) {
            if (Test-Path -LiteralPath $path) { throw "Residual payload: $($entry.path)" }
        } elseif (!(Test-Path -LiteralPath $path -PathType Leaf) -or
                  (Get-FileHash -LiteralPath $path).Hash -ne $entry.sha256) {
            throw "Payload mismatch: $($entry.path)"
        }
    }
}

function Start-LabShortcut($State,$Existing,[scriptblock]$OpenLink) {
    if ($Existing.Count) { throw 'Viewer already running' }
    $installed = $State.Clone()
    $installed.Phase = 'Installed'
    Assert-Lifecycle @installed
    $process = & $OpenLink (Join-Path $State.Desktop 'PDFXI.lnk')
    if (!$process -or $process.Id -le 0 -or $process.Started -le 0) {
        throw 'Missing shortcut launch identity'
    }
    return "$($process.Id):$($process.Started)"
}

function Assert-RunningViewer($State,$Receipt,$Observed,$ExpectedSession) {
    if ($Receipt -cnotmatch '^[1-9]\d*:[1-9]\d*$' -or
        $Receipt -cne "$($Observed.Id):$($Observed.Started)") { throw 'Wrong process identity' }
    if ($Observed.Session -ne $ExpectedSession) { throw 'Wrong viewer session' }
    if ($Observed.Exited -ne $false) { throw 'Viewer exited' }
    if (!$Observed.Window) { throw 'No viewer window' }
    if ($Observed.Path -ne (Join-Path $State.App 'pdfxi-ui.exe')) { throw 'Wrong viewer executable' }
    if ($Observed.FileVersion -ne $State.Manifest.version -or
        $Observed.ProductVersion -ne $State.Manifest.version) { throw 'Wrong viewer version' }
    if ($Observed.Pdfium.Count -ne 1 -or
        $Observed.Pdfium[0] -ne (Join-Path $State.App 'pdfium.dll')) { throw 'Wrong loaded PDFium' }
}

$file = Check-Inputs $Candidate
"INPUT VERIFIED $file sha256=$InstallerHash manifest=$ManifestHash"
if ($PrepareDirectory) {
    if (Test-Path -LiteralPath $PrepareDirectory) { throw 'Guest inputs require a fresh directory' }
    $dest = (New-Item -Path $PrepareDirectory -ItemType Directory).FullName
    foreach ($leaf in $file,"$file.sha256",'manifest.json') {
        Copy-Item -LiteralPath (Join-Path $Candidate $leaf) -Destination $dest
    }
    Copy-Item -LiteralPath $PSCommandPath -Destination $dest
    $null = Check-Inputs $dest
    "GUEST INPUTS ONLY: $dest"
}
if ($GuestCheck -or $Phase) {
    $os = Get-CimInstance Win32_OperatingSystem
    if ($os.ProductType -ne 1 -or [int]$os.BuildNumber -lt 22000 -or
        $env:PROCESSOR_ARCHITECTURE -ne 'AMD64') { throw 'Windows 11 x64 client required' }
}
if ($GuestCheck) {
    $user = [Security.Principal.WindowsIdentity]::GetCurrent()
    if ($user.Groups.Value -contains 'S-1-5-32-544') { throw 'Use a non-administrator account' }
}
if ($GuestCheck) {
    foreach ($tool in 'rustc.exe','cargo.exe','iscc.exe','pdfium.dll','pdfxi-ui.exe') {
        if (Get-Command $tool -ErrorAction SilentlyContinue) { throw "Preinstalled tool: $tool" }
    }
    $paths = @(
        'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{4C1F0A46-8E5B-4D2A-9C77-2B6A1E9F3D10}_is1',
        "$env:LOCALAPPDATA\Programs\PDFXI", "$env:APPDATA\PDFXI",
        "$env:LOCALAPPDATA\pdfxi\pdfium", "$env:USERPROFILE\.cargo\bin\rustc.exe",
        "$env:LOCALAPPDATA\Programs\Inno Setup 6", "${env:ProgramFiles(x86)}\Inno Setup 6",
        "$env:ProgramFiles\Inno Setup 6", "$env:SystemRoot\System32\pdfium.dll"
    )
    foreach ($path in $paths) {
        if (Test-Path -LiteralPath $path) { throw "Guest not clean: $path" }
    }
    "Guest prerequisite checks passed on build $($os.BuildNumber); isolation still requires independent confirmation."
}
if ($Phase) {
    $app = Join-Path $env:LOCALAPPDATA 'Programs\PDFXI'
    $docs = if ($TestDocuments) {
        [IO.Path]::GetFullPath($TestDocuments)
    } else {
        Join-Path ([Environment]::GetFolderPath('MyDocuments')) 'PDFXI-Lab'
    }
    $settings = Join-Path $env:APPDATA 'PDFXI\settings.toml'
    if ($Phase -eq 'Baseline') {
        "PreservedHash=$(Get-PreservationHash $app $docs $settings)"
    } else {
        $keys = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall'
        $entries = @(if (Test-Path -LiteralPath $keys) {
            foreach ($key in Get-ChildItem -LiteralPath $keys) {
                $row = Get-ItemProperty -LiteralPath $key.PSPath
                if ($key.PSChildName -eq $registrationKey -or $row.DisplayName -match '^PDFXI(?:$| \d)') {
                    $row
                }
            }
        })
        $state = @{
            App=$app; Documents=$docs; Settings=$settings; Registrations=$entries
            Desktop=[Environment]::GetFolderPath('DesktopDirectory')
            Menu=Join-Path ([Environment]::GetFolderPath('Programs')) 'PDFXI'
            Manifest=Get-Content -Raw -LiteralPath (Join-Path $Candidate 'manifest.json') | ConvertFrom-Json
            Pin=$ManifestHash; Phase=$Phase; PreservedHash=$PreservedHash
        }
        if ($Phase -in 'Launch','Running') {
            if (!$AuthorizedHost) { throw 'Confirm authorized host test before viewer checks' }
            $state.Phase = 'Installed'
            $session = (Get-Process -Id $PID).SessionId
            $viewers = @(Get-Process | Where-Object {
                $_.ProcessName -eq 'pdfxi-ui' -and $_.SessionId -eq $session
            })
            if ($Phase -eq 'Launch') {
                $receipt = Start-LabShortcut $state $viewers {
                    param($Shortcut)
                    $child = Start-Process -FilePath $Shortcut -PassThru
                    if (!$child -or $child.HasExited -or $child.MainModule.FileName -ne "$app\pdfxi-ui.exe") {
                        throw 'Shortcut did not return the installed viewer'
                    }
                    @{Id=$child.Id; Started=$child.StartTime.ToUniversalTime().Ticks}
                }
                "LaunchReceipt=$receipt (running verification still required)"
                return
            }
            Assert-Lifecycle @state
            if ($viewers.Count -ne 1) { throw 'Expected exactly one viewer in this session' }
            $proc = $viewers[0]
            $main = $proc.MainModule
            $observed = @{
                Id=$proc.Id; Started=$proc.StartTime.ToUniversalTime().Ticks
                Session=$proc.SessionId; Window=$proc.MainWindowHandle.ToInt64()
                Path=$main.FileName; FileVersion=$main.FileVersionInfo.FileVersion
                ProductVersion=$main.FileVersionInfo.ProductVersion
                Pdfium=@($proc.Modules | Where-Object ModuleName -eq 'pdfium.dll' | ForEach-Object FileName)
                Exited=$proc.HasExited
            }
            Assert-RunningViewer $state $LaunchReceipt $observed $session
            "Viewer=$($observed.Path) version=$($observed.FileVersion) PDFium=$($observed.Pdfium) receipt=$LaunchReceipt"
        } else {
            Assert-Lifecycle @state
        }
        "Verified $Phase file, shortcut and registration state for $InstallerHash"
    }
}
'Setup not executed.'
