# Windows PowerShell 5.1: synthetic publish safeguards and fake GitHub CLI tests.
$ErrorActionPreference = 'Stop'
function Reject([scriptblock]$Action, [string]$Reason) {
    try { & $Action } catch {
        if ($_.Exception.Message -notmatch $Reason) { throw }
        "PASS rejected $Reason"
        return
    }
    throw "Expected rejection: $Reason"
}
function Check([bool]$Condition, [string]$Message) {
    if (!$Condition) { throw $Message }
}

# Direct qualification schema checks on the real script functions.
. ./scripts/publish.ps1
$sha = '1' * 40
$digest = '2' * 64
$manifest = '3' * 64
$proof = @{
    commit=$sha; installer=$digest; manifestSha256=$manifest; signing='NotSigned'
    skips=0; fuzz='PASS'; windows='PASS'; ci='PASS'
    legal='PASS'; reproducible='PASS'; review='ACCEPT'
}
Assert-QualificationRecord $proof $sha $digest $manifest
'PASS qualification record accepted'
foreach ($key in $proof.Keys) {
    $invalid = $proof.Clone()
    $invalid.Remove($key)
    Reject { Assert-QualificationRecord $invalid $sha $digest $manifest } 'Invalid qualification|Missing qualification'
}
$bad = $proof.Clone(); $bad.skips = 1
Reject { Assert-QualificationRecord $bad $sha $digest $manifest } 'Invalid qualification'
$bad = $proof.Clone(); $bad.fuzz = 'SKIP'
Reject { Assert-QualificationRecord $bad $sha $digest $manifest } 'Missing qualification: fuzz'
$bad = $proof.Clone(); $bad.ci = 'SKIP'
Reject { Assert-QualificationRecord $bad $sha $digest $manifest } 'Missing qualification: ci'
$bad = $proof.Clone(); $bad.manifestSha256 = '4' * 64
Reject { Assert-QualificationRecord $bad $sha $digest $manifest } 'Invalid qualification'
$bad = $proof.Clone(); $bad.signing = 'Valid'
Reject { Assert-QualificationRecord $bad $sha $digest $manifest } 'Invalid qualification.*signing status'

$temp = Join-Path ([IO.Path]::GetTempPath()) ('pdfxi-publish-test-' + [guid]::NewGuid())
$oldPath = $env:PATH
$oldToken = $env:GH_TOKEN
$secret = 'pdfxi-super-secret-token-' + [guid]::NewGuid().ToString('N')
$allOutput = @()
try {
    $null = New-Item -ItemType Directory -Path $temp
    $null = New-Item -ItemType Directory -Path "$temp/scripts"
    $null = New-Item -ItemType Directory -Path "$temp/docs/releases"
    $null = New-Item -ItemType Directory -Path "$temp/candidate/staging/pdfium-licenses"
    Copy-Item scripts/publish.ps1 "$temp/scripts/publish.ps1"
    # Fake CLI binary for gh, git and cargo, dispatched by executable name.
    $source = @'
using System;
using System.Collections.Generic;
using System.IO;
using System.Security.Cryptography;
using System.Text;

class FakeCli {
    static string Esc(string value) {
        return value.Replace("\\", "\\\\").Replace("\"", "\\\"").Replace("\r", "\\r").Replace("\n", "\\n").Replace("\t", "\\t");
    }
    static string Sha(string path) {
        using (var algorithm = SHA256.Create())
        using (var stream = File.OpenRead(path)) {
            var bytes = algorithm.ComputeHash(stream);
            var builder = new StringBuilder();
            foreach (var b in bytes) builder.Append(b.ToString("x2"));
            return builder.ToString();
        }
    }
    static string Scenario() {
        return File.Exists("scenario") ? File.ReadAllText("scenario").Trim() : "normal";
    }
    static void Log(string line) {
        File.AppendAllText("calls", line + Environment.NewLine);
    }
    static int Unexpected(string name) {
        File.AppendAllText("unexpected", name + Environment.NewLine);
        return 90;
    }
    static string AssetState(string dir) {
        if (!Directory.Exists(dir)) return "[]";
        var rows = new List<string>();
        var files = Directory.GetFiles(dir);
        Array.Sort(files, StringComparer.Ordinal);
        foreach (var file in files) {
            var lines = File.ReadAllLines(file);
            var state = lines.Length > 0 ? lines[0] : "";
            var digest = lines.Length > 1 ? lines[1] : "";
            string digestJson = digest.Length == 0 ? "null" : "\"" + Esc(digest) + "\"";
            rows.Add("{\"name\":\"" + Esc(Path.GetFileName(file)) + "\",\"state\":\"" + Esc(state) + "\",\"digest\":" + digestJson + "}");
        }
        return "[" + String.Join(",", rows.ToArray()) + "]";
    }
    static void RequireDraft() {
        if (!File.Exists("release_exists")) throw new Exception("release state missing");
        if (File.ReadAllText("release_draft").Trim() != "true") throw new Exception("release is not draft");
    }
    static int Main(string[] args) {
        Console.OutputEncoding = new UTF8Encoding(false);
        string program = Path.GetFileName(Environment.GetCommandLineArgs()[0]).ToLowerInvariant();
        string command = String.Join(" ", args);
        string scenario = Scenario();
        if (program == "git.exe") {
            if (command == "rev-parse HEAD" || command == "rev-parse refs/tags/v1.2.3^{commit}") {
                if (command.StartsWith("rev-parse refs") && scenario == "wrong-tag") {
                    Console.WriteLine(new string('0', 40));
                } else {
                    Console.WriteLine(new string('1', 40));
                }
                return 0;
            }
            if (command == "remote get-url origin") { Console.WriteLine(scenario == "wrong-origin" ? "https://github.com/other/pdfxi.git" : "https://github.com/chucky747/pdfxi.git"); return 0; }
            if (command == "branch --show-current") { Console.WriteLine(scenario == "wrong-branch" ? "feature" : "main"); return 0; }
            if (command == "status --porcelain --untracked-files=all" || command == "--no-optional-locks status --porcelain --untracked-files=all") {
                if (scenario == "dirty") Console.WriteLine(" M source.rs");
                return 0;
            }
            if (command == "ls-remote origin refs/heads/main refs/tags/v1.2.3 refs/tags/v1.2.3^{}") {
                string head = new string('1', 40);
                string main = scenario == "wrong-main" ? new string('2', 40) : head;
                string tag = scenario == "wrong-tag" ? new string('0', 40) : head;
                Console.WriteLine(main + "\trefs/heads/main");
                Console.WriteLine(tag + "\trefs/tags/v1.2.3^{}");
                return 0;
            }
            return Unexpected("git " + command);
        }
        if (program == "cargo.exe") {
            if (command == "xtask verify") return scenario == "verify-fail" ? 1 : 0;
            if (command == "xtask goal-verify --all") return scenario == "goal-fail" ? 1 : 0;
            return Unexpected("cargo " + command);
        }
        if (program != "gh.exe") return Unexpected(program + " " + command);
        Log(command);
        if (args.Length >= 4 && args[0] == "api" && args[1] == "--hostname" && args[2] == "github.com" && args[3] == "--method") {
            if (args.Length > 4 && args[4] == "GET" && command.EndsWith("--jq .permissions.push")) {
                if (scenario == "offline") return 44;
                Console.WriteLine(scenario == "denied" ? "false" : "true");
                return 0;
            }
            if (args.Length > 4 && args[4] == "PATCH" && command.Contains("repos/chucky747/pdfxi/releases/10")) {
                if (scenario == "patch-fail") return 1;
                RequireDraft();
                File.WriteAllText("release_draft", "false");
                File.WriteAllText("release_url", "https://github.com/chucky747/pdfxi/releases/tag/v1.2.3");
                return scenario == "patch-lost" ? 45 : 0;
            }
            return Unexpected("gh api " + command);
        }
        if (args.Length >= 3 && args[0] == "release" && args[1] == "view" && args[2] == "v1.2.3") {
            if (!File.Exists("release_exists")) {
                Console.Error.WriteLine("release not found");
                return 1;
            }
            bool draft = File.ReadAllText("release_draft").Trim() == "true";
            string url = File.Exists("release_url") ? File.ReadAllText("release_url").Trim() : "";
            Console.WriteLine("{\"databaseId\":10,\"tagName\":\"v1.2.3\",\"isDraft\":" + (draft ? "true" : "false") +
                ",\"isPrerelease\":" + (scenario == "prerelease" ? "true" : "false") + ",\"body\":\"" + Esc(File.ReadAllText("release_body")) +
                "\",\"assets\":" + AssetState("assets") + ",\"url\":\"" + Esc(url) + "\"}");
            return 0;
        }
        if (args.Length >= 3 && args[0] == "release" && args[1] == "create" && args[2] == "v1.2.3") {
            if (!command.Contains("--draft") || !command.Contains("--verify-tag")) return Unexpected("gh create flags");
            int noteIndex = Array.IndexOf(args, "--notes-file");
            if (noteIndex < 0 || noteIndex + 1 >= args.Length) return Unexpected("gh create notes");
            if (File.Exists("release_exists")) return 40;
            File.WriteAllText("release_exists", "1");
            File.WriteAllText("release_draft", "true");
            File.WriteAllText("release_body", File.ReadAllText(args[noteIndex + 1]));
            File.WriteAllText("release_url", "");
            if (!Directory.Exists("assets")) Directory.CreateDirectory("assets");
            return 0;
        }
        if (args.Length >= 4 && args[0] == "release" && args[1] == "upload" && args[2] == "v1.2.3") {
            RequireDraft();
            string path = args[3];
            string name = Path.GetFileName(path);
            bool clobber = command.Contains("--clobber");
            if (!Directory.Exists("assets")) Directory.CreateDirectory("assets");
            string target = Path.Combine("assets", name);
            if (File.Exists(target) && !clobber) return 41;
            int count = 0;
            if (File.Exists("upload-count")) Int32.TryParse(File.ReadAllText("upload-count").Trim(), out count);
            count++;
            File.WriteAllText("upload-count", count.ToString());
            if (scenario == "upload-fail" && count >= 2) return 45;
            File.WriteAllText(target, "uploaded" + Environment.NewLine + "sha256:" + Sha(path));
            return 0;
        }
        if (args.Length >= 4 && args[0] == "release" && args[1] == "download" && args[2] == "v1.2.3") {
            int patternIndex = Array.IndexOf(args, "--pattern");
            int dirIndex = Array.IndexOf(args, "--dir");
            if (patternIndex < 0 || dirIndex < 0) return Unexpected("gh download flags");
            string pattern = args[patternIndex + 1];
            string dir = args[dirIndex + 1];
            if (Path.GetFileName(pattern) != pattern) return Unexpected("gh download pattern");
            string source = Path.Combine(Directory.GetCurrentDirectory(), "candidate", pattern);
            string target = Path.Combine(dir, pattern);
            if (scenario == "corrupt") File.WriteAllText(target, "corrupt");
            else File.Copy(source, target, true);
            return 0;
        }
        return Unexpected("gh " + command);
    }
}
'@
    Add-Type -TypeDefinition $source -OutputAssembly "$temp/gh.exe" -OutputType ConsoleApplication
    Copy-Item "$temp/gh.exe" "$temp/git.exe"
    Copy-Item "$temp/gh.exe" "$temp/cargo.exe"

    # Fixture repository files and release materials.
    foreach ($src in 'LICENSE','NOTICE','README.md','docs/THIRD_PARTY.md','deny.toml') {
        $leaf = Split-Path $src -Leaf
        $targetRoot = Join-Path $temp $src
        $targetStage = Join-Path "$temp/candidate/staging" $leaf
        $parent = Split-Path $targetRoot -Parent
        if (!(Test-Path -LiteralPath $parent)) { $null = New-Item -ItemType Directory -Path $parent }
        Copy-Item -LiteralPath $src -Destination $targetRoot
        Copy-Item -LiteralPath $src -Destination $targetStage
    }
    [IO.File]::WriteAllText("$temp/Cargo.toml", "[workspace.package]`nversion = `"1.2.3`"`n", [Text.UTF8Encoding]::new($false))
    [IO.File]::WriteAllText("$temp/Cargo.lock", "[[package]]`nname = `"fixture`"`nversion = `"1.2.3`"`n", [Text.UTF8Encoding]::new($false))
    $notesText = "# PDFXI 1.2.3 release notes`n`nFixture notes with an em dash $([char]0x2014) and caf$([char]0xe9).`n"
    [IO.File]::WriteAllText("$temp/docs/releases/1.2.3.md", $notesText, [Text.UTF8Encoding]::new($false))
    $name = 'pdfxi-setup-1.2.3-windows-x86_64.exe'
    Copy-Item "$temp/gh.exe" "$temp/candidate/$name"
    $digest = (Get-FileHash "$temp/candidate/$name").Hash.ToLowerInvariant()
    [IO.File]::WriteAllText("$temp/candidate/$name.sha256", "$digest  $name`n", [Text.UTF8Encoding]::new($false))
    [IO.File]::WriteAllText("$temp/candidate/staging/pdfxi.exe", 'fixture cli', [Text.UTF8Encoding]::new($false))
    [IO.File]::WriteAllText("$temp/candidate/staging/pdfxi-ui.exe", 'fixture viewer', [Text.UTF8Encoding]::new($false))
    $cache = if ($env:PDFIUM_DIR) { $env:PDFIUM_DIR } else { "$env:LOCALAPPDATA/pdfxi/pdfium" }
    Copy-Item "$cache/bin/pdfium.dll" "$temp/candidate/staging/pdfium.dll"
    Copy-Item "$cache/LICENSE" "$temp/candidate/staging/pdfium-licenses/LICENSE.txt"
    Copy-Item "$cache/licenses/*" "$temp/candidate/staging/pdfium-licenses/"
    $stage = "$temp/candidate/staging"
    $entries = foreach ($file in Get-ChildItem -LiteralPath $stage -Recurse -File | Sort-Object FullName) {
        @{ path = $file.FullName.Substring($stage.Length + 1); sha256 = (Get-FileHash $file.FullName).Hash.ToLowerInvariant() }
    }
    $materials = @{
        package='pdfxi-setup'; version='1.2.3'; host='windows/x86_64'; files=$entries
        cargo_lock_sha256=(Get-FileHash "$temp/Cargo.lock").Hash.ToLowerInvariant(); crates=@('fixture@1.2.3')
        pdfium=@{ tag='chromium/8165'; dll='pdfium.dll'; licences='pdfium-licenses\'; sha256=(Get-FileHash "$stage/pdfium.dll").Hash.ToLowerInvariant() }
    }
    $manifestJson = $materials | ConvertTo-Json -Depth 6
    [IO.File]::WriteAllText("$stage/manifest.json", $manifestJson, [Text.UTF8Encoding]::new($false))
    Copy-Item "$stage/manifest.json" "$temp/candidate/manifest.json"
    $manifestHash = (Get-FileHash "$temp/candidate/manifest.json").Hash.ToLowerInvariant()
    $sidecarHash = (Get-FileHash "$temp/candidate/$name.sha256").Hash.ToLowerInvariant()
    $proof = @{
        commit=$sha; installer=$digest; manifestSha256=$manifestHash; signing='NotSigned'; skips=0
        fuzz='PASS'; windows='PASS'; ci='PASS'; legal='PASS'; reproducible='PASS'; review='ACCEPT'
    }
    $proofJson = $proof | ConvertTo-Json
    [IO.File]::WriteAllText("$temp/proof.json", $proofJson, [Text.UTF8Encoding]::new($false))
    [IO.File]::WriteAllText("$temp/scripts/env.ps1", "param([string]`$Lane='integrator')`n`$env:PATH = `"`$PWD;`$PSHOME;`$env:PATH`"`n", [Text.UTF8Encoding]::new($false))

    function Clear-State {
        foreach ($file in 'release_exists','release_draft','release_body','release_url','upload-count','calls','unexpected') {
            Remove-Item -LiteralPath "$temp/$file" -Force -ErrorAction SilentlyContinue
        }
        if (Test-Path -LiteralPath "$temp/assets") {
            Get-ChildItem -LiteralPath "$temp/assets" -File | Remove-Item -Force
            Remove-Item -LiteralPath "$temp/assets" -Force
        }
        [IO.File]::WriteAllText("$temp/scenario", 'normal', [Text.UTF8Encoding]::new($false))
    }
    function Set-ExactDraft {
        Clear-State
        [IO.File]::WriteAllText("$temp/release_exists", '1', [Text.UTF8Encoding]::new($false))
        [IO.File]::WriteAllText("$temp/release_draft", 'true', [Text.UTF8Encoding]::new($false))
        [IO.File]::WriteAllText("$temp/release_body", $notesText, [Text.UTF8Encoding]::new($false))
        [IO.File]::WriteAllText("$temp/release_url", '', [Text.UTF8Encoding]::new($false))
        $null = New-Item -ItemType Directory -Path "$temp/assets"
        [IO.File]::WriteAllText("$temp/assets/$name", "uploaded`nsha256:$digest`n", [Text.UTF8Encoding]::new($false))
        [IO.File]::WriteAllText("$temp/assets/$name.sha256", "uploaded`nsha256:$sidecarHash`n", [Text.UTF8Encoding]::new($false))
        [IO.File]::WriteAllText("$temp/assets/manifest.json", "uploaded`nsha256:$manifestHash`n", [Text.UTF8Encoding]::new($false))
    }
    function Read-Calls {
        if (Test-Path -LiteralPath "$temp/calls") { return @(Get-Content -LiteralPath "$temp/calls" | Where-Object { $_ }) }
        return @()
    }
    function Count-Writes($Calls) {
        return @($Calls | Where-Object { $_ -match '^release (create|upload|delete)| --method PATCH ' }).Count
    }
    function Run-Publish {
        param([string]$Mode, [string]$Scenario = 'normal', [string]$Approved = $digest, [string]$Commit = $sha)
        [IO.File]::WriteAllText("$temp/scenario", $Scenario, [Text.UTF8Encoding]::new($false))
        $argsList = @('-Mode',$Mode,'-Commit',$Commit,'-OutputDir',"$temp/candidate",'-Qualification',"$temp/proof.json",'-ApprovedSha256',$Approved)
        $output = & {
            $ErrorActionPreference = 'Continue'
            & "$PSHOME/powershell.exe" -NoProfile -ExecutionPolicy Bypass -File scripts/publish.ps1 @argsList 2>&1 | ForEach-Object { $_.ToString() }
        }
        $code = $LASTEXITCODE
        $script:allOutput += $output
        return @{ Code = $code; Output = @($output) }
    }
    function Assert-CleanRun($Result, [string]$Pattern, [string]$Label) {
        if ((Test-Path -LiteralPath "$temp/unexpected") -or ($Result.Output -join "`n") -notmatch $Pattern) {
            throw "$Label output mismatch: $($Result.Output -join ' | ')"
        }
    }

    Push-Location $temp
    try {
        $env:GH_TOKEN = $secret

        # Dry-run: valid inputs, no draft, no writes.
        Clear-State
        $r = Run-Publish DryRun
        Check ($r.Code -eq 0) 'dry-run should exit 0'
        Assert-CleanRun $r 'DRY RUN: draft missing' 'dry-run'
        $calls = Read-Calls
        Check ((Count-Writes $calls) -eq 0) 'dry-run wrote'
        Check (@($calls | Where-Object { $_ -match '^release (create|upload|download|delete)' -or $_ -match ' --method PATCH ' }).Count -eq 0) 'dry-run made a write/download call'
        'PASS dry-run makes no writes'

        # Insufficient permissions / network failure: no draft read or write.
        Clear-State
        $r = Run-Publish DryRun 'denied'
        Check ($r.Code -ne 0) 'denied should fail'
        Assert-CleanRun $r 'write access missing' 'denied'
        Check ((Count-Writes (Read-Calls)) -eq 0) 'denied wrote'
        'PASS insufficient permissions cannot write'
        Clear-State
        $r = Run-Publish DryRun 'offline'
        Check ($r.Code -ne 0) 'offline should fail'
        Assert-CleanRun $r 'write access missing' 'offline'
        Check ((Count-Writes (Read-Calls)) -eq 0) 'offline wrote'
        'PASS GitHub network error cannot write'

        # Wrong tag commit.
        Clear-State
        $r = Run-Publish DryRun 'wrong-tag'
        Check ($r.Code -ne 0) 'wrong tag should fail'
        Assert-CleanRun $r 'peeled annotated tag' 'wrong-tag'
        Check ((Count-Writes (Read-Calls)) -eq 0) 'wrong tag wrote'
        'PASS wrong tag commit cannot publish'

        # Skipped checks and failed verification.
        Clear-State
        $proof.skips = 1
        [IO.File]::WriteAllText("$temp/proof.json", ($proof | ConvertTo-Json), [Text.UTF8Encoding]::new($false))
        $r = Run-Publish DryRun
        Check ($r.Code -ne 0) 'skipped check should fail'
        Assert-CleanRun $r 'Invalid qualification' 'skipped'
        Check ((Count-Writes (Read-Calls)) -eq 0) 'skipped wrote'
        $proof.skips = 0
        [IO.File]::WriteAllText("$temp/proof.json", ($proof | ConvertTo-Json), [Text.UTF8Encoding]::new($false))
        'PASS skipped check cannot publish'
        Clear-State
        $r = Run-Publish DryRun 'verify-fail'
        Check ($r.Code -ne 0) 'project verify failure should fail'
        Assert-CleanRun $r 'Project verification failed' 'verify-fail'
        Clear-State
        $r = Run-Publish DryRun 'goal-fail'
        Check ($r.Code -ne 0) 'goal verify failure should fail'
        Assert-CleanRun $r 'Full release verification failed' 'goal-fail'
        Check ((Count-Writes (Read-Calls)) -eq 0) 'goal failure wrote'
        'PASS failed project verification cannot publish'

        # Mismatched approved digest, manifest binding, and notes.
        Clear-State
        $r = Run-Publish DryRun -Approved ('4' * 64)
        Check ($r.Code -ne 0) 'wrong approved digest should fail'
        Assert-CleanRun $r 'Approval does not match installer' 'digest-mismatch'
        Check ((Count-Writes (Read-Calls)) -eq 0) 'digest mismatch wrote'
        'PASS mismatched approved hash cannot publish'
        Clear-State
        $proof.manifestSha256 = '4' * 64
        [IO.File]::WriteAllText("$temp/proof.json", ($proof | ConvertTo-Json), [Text.UTF8Encoding]::new($false))
        $r = Run-Publish DryRun
        Check ($r.Code -ne 0) 'manifest binding mismatch should fail'
        Assert-CleanRun $r 'Invalid qualification' 'manifest-mismatch'
        $proof.manifestSha256 = $manifestHash
        [IO.File]::WriteAllText("$temp/proof.json", ($proof | ConvertTo-Json), [Text.UTF8Encoding]::new($false))
        'PASS mismatched manifest qualification cannot publish'
        $proof.signing = 'Valid'
        [IO.File]::WriteAllText("$temp/proof.json", ($proof | ConvertTo-Json), [Text.UTF8Encoding]::new($false))
        $r = Run-Publish DryRun
        Check ($r.Code -ne 0) 'signing mismatch should fail'
        Assert-CleanRun $r 'Invalid qualification.*signing status' 'signing-mismatch'
        Check ((Count-Writes (Read-Calls)) -eq 0) 'signing mismatch wrote'
        $proof.signing = 'NotSigned'
        [IO.File]::WriteAllText("$temp/proof.json", ($proof | ConvertTo-Json), [Text.UTF8Encoding]::new($false))
        'PASS qualification signing status bound to installer'
        Move-Item "$temp/docs/releases/1.2.3.md" "$temp/saved-notes"
        $r = Run-Publish DryRun
        Check ($r.Code -ne 0) 'missing notes should fail'
        Assert-CleanRun $r 'Missing release notes' 'missing-notes'
        [IO.File]::WriteAllText("$temp/docs/releases/1.2.3.md", "# PDFXI 1.2.4 release notes`nWrong version", [Text.UTF8Encoding]::new($false))
        $r = Run-Publish DryRun
        Check ($r.Code -ne 0) 'wrong notes should fail'
        Assert-CleanRun $r 'Invalid release notes' 'wrong-notes'
        Move-Item "$temp/saved-notes" "$temp/docs/releases/1.2.3.md" -Force
        'PASS versioned release notes enforced'

        # License inventory and distribution scope.
        [IO.File]::WriteAllText("$stage/pdfium-licenses/extra.txt", 'unexpected', [Text.UTF8Encoding]::new($false))
        Reject { Assert-ReleaseMaterials $temp $stage $materials } 'PDFium license inventory'
        Remove-Item -LiteralPath "$stage/pdfium-licenses/extra.txt" -Force
        'PASS license inventory enforced'
        [IO.File]::WriteAllText("$temp/candidate/extra.zip", 'archive', [Text.UTF8Encoding]::new($false))
        $r = Run-Publish DryRun
        Check ($r.Code -ne 0) 'archive should fail'
        Assert-CleanRun $r 'Unexpected output entry|Unexpected archive' 'zip'
        Remove-Item -LiteralPath "$temp/candidate/extra.zip" -Force
        'PASS archive excluded from approved distribution scope'
        $r = Run-Publish DryRun -Commit ('9' * 40)
        Check ($r.Code -ne 0) 'wrong commit should fail'
        Assert-CleanRun $r 'Commit does not match HEAD' 'commit-mismatch'
        'PASS wrong commit cannot publish'

        # Working tree, origin, branch and remote-main mismatches make no writes.
        Clear-State
        $r = Run-Publish DryRun 'dirty'
        Check ($r.Code -ne 0) 'dirty working tree should fail'
        Assert-CleanRun $r 'Dirty working tree' 'dirty'
        Check ((Count-Writes (Read-Calls)) -eq 0) 'dirty tree wrote'
        'PASS dirty working tree cannot publish'
        Clear-State
        $r = Run-Publish DryRun 'wrong-origin'
        Check ($r.Code -ne 0) 'wrong origin should fail'
        Assert-CleanRun $r 'Unexpected origin' 'wrong-origin'
        Check ((Count-Writes (Read-Calls)) -eq 0) 'wrong origin wrote'
        'PASS wrong origin cannot publish'
        Clear-State
        $r = Run-Publish DryRun 'wrong-branch'
        Check ($r.Code -ne 0) 'wrong branch should fail'
        Assert-CleanRun $r 'Use main' 'wrong-branch'
        Check ((Count-Writes (Read-Calls)) -eq 0) 'wrong branch wrote'
        'PASS wrong branch cannot publish'
        Clear-State
        $r = Run-Publish DryRun 'wrong-main'
        Check ($r.Code -ne 0) 'wrong remote main should fail'
        Assert-CleanRun $r 'matching main and peeled annotated tag' 'wrong-main'
        Check ((Count-Writes (Read-Calls)) -eq 0) 'wrong remote main wrote'
        'PASS remote main mismatch cannot publish'

        # Unexpected draft asset, wrong notes, prerelease and already-published state fail closed.
        Set-ExactDraft
        [IO.File]::WriteAllText("$temp/assets/extra.txt", "uploaded`nsha256:$('5'*64)`n", [Text.UTF8Encoding]::new($false))
        $r = Run-Publish DryRun 'normal'
        Check ($r.Code -ne 0) 'unexpected draft asset should fail'
        Assert-CleanRun $r 'Unexpected draft asset: extra\.txt' 'draft-extra'
        Check ((Count-Writes (Read-Calls)) -eq 0) 'unexpected draft asset wrote'
        'PASS unexpected draft asset cannot publish'
        Set-ExactDraft
        [IO.File]::WriteAllText("$temp/release_body", 'wrong notes', [Text.UTF8Encoding]::new($false))
        $r = Run-Publish DryRun 'normal'
        Check ($r.Code -ne 0) 'wrong draft notes should fail'
        Assert-CleanRun $r 'Unexpected draft metadata or notes' 'draft-notes'
        Check ((Count-Writes (Read-Calls)) -eq 0) 'wrong draft notes wrote'
        'PASS wrong draft notes cannot publish'
        Set-ExactDraft
        $r = Run-Publish DryRun 'prerelease'
        Check ($r.Code -ne 0) 'prerelease draft should fail'
        Assert-CleanRun $r 'Unexpected draft metadata or notes' 'draft-prerelease'
        Check ((Count-Writes (Read-Calls)) -eq 0) 'prerelease draft wrote'
        'PASS prerelease draft metadata cannot publish'
        Set-ExactDraft
        [IO.File]::WriteAllText("$temp/release_draft", 'false', [Text.UTF8Encoding]::new($false))
        $r = Run-Publish DryRun 'normal'
        Check ($r.Code -ne 0) 'published release dry-run should fail'
        Assert-CleanRun $r 'Release already published' 'published-dryrun'
        Check ((Count-Writes (Read-Calls)) -eq 0) 'published release wrote'
        'PASS already-published release refuses publication'

        # Partial upload failure then idempotent resume.
        Clear-State
        $r = Run-Publish Draft 'upload-fail'
        Check ($r.Code -ne 0) 'partial upload failure should fail'
        Assert-CleanRun $r 'Draft upload status unknown' 'partial-fail'
        $assetsNow = @(Get-ChildItem "$temp/assets" -File | Where-Object Name)
        Check ($assetsNow.Count -eq 1) "partial upload should leave 1 asset, got $($assetsNow.Count)"
        $calls = Read-Calls
        Check ((Count-Writes $calls) -ge 2 -and @($calls | Where-Object { $_ -match ' --method PATCH ' }).Count -eq 0) 'partial upload write sequence'
        'PASS partial upload stops without publication'
        Remove-Item -LiteralPath "$temp/calls" -Force -ErrorAction SilentlyContinue
        $r = Run-Publish Draft 'normal'
        Check ($r.Code -eq 0) 'resume draft should exit 0'
        Assert-CleanRun $r 'DRAFT VERIFIED tag=v1.2.3 id=10 assets=3' 'resume'
        $calls = Read-Calls
        Check (@($calls | Where-Object { $_ -match '^release create ' }).Count -eq 0) 'resume recreated draft'
        Check (@($calls | Where-Object { $_ -match '^release upload ' }).Count -eq 2) 'resume did not upload exactly two missing assets'
        Check ((Count-Writes $calls) -eq 2) 'resume wrote unexpected operation'
        Check (@(Get-ChildItem "$temp/assets" -File).Count -eq 3) 'resume draft asset count'
        'PASS partial upload resumes idempotently'

        # Draft mismatch and corrupt download cannot publish.
        Set-ExactDraft
        [IO.File]::WriteAllText("$temp/assets/$name", "uploaded`nsha256:$('0'*64)`n", [Text.UTF8Encoding]::new($false))
        $r = Run-Publish Publish 'normal'
        Check ($r.Code -ne 0) 'mismatched draft digest should fail'
        Assert-CleanRun $r 'Release digest mismatch' 'digest-mismatch-draft'
        Check (@((Read-Calls) | Where-Object { $_ -match ' --method PATCH |^release download ' }).Count -eq 0) 'mismatch draft wrote/downloaded'
        'PASS mismatched draft hash cannot publish'
        Set-ExactDraft
        $r = Run-Publish Publish 'corrupt'
        Check ($r.Code -ne 0) 'corrupt draft download should fail'
        Assert-CleanRun $r 'Draft download mismatch' 'corrupt'
        Check (@((Read-Calls) | Where-Object { $_ -match ' --method PATCH ' }).Count -eq 0) 'corrupt download wrote'
        'PASS mismatched downloaded bytes cannot publish'

        # Successful publish of exact draft, then generic URL readback.
        Set-ExactDraft
        $r = Run-Publish Publish 'normal'
        Check ($r.Code -eq 0) "publish should exit 0: $($r.Output -join ' | ')"
        Assert-CleanRun $r 'https://github.com/chucky747/pdfxi/releases/tag/v1\.2\.3' 'publish'
        $calls = Read-Calls
        Check (@($calls | Where-Object { $_ -match '^release download ' }).Count -eq 3) 'publish did not download all 3 assets'
        Check (@($calls | Where-Object { $_ -match ' --method PATCH ' }).Count -eq 1) 'publish did not PATCH exactly once'
        Check ((Get-Content "$temp/release_draft" -Raw).Trim() -eq 'false') 'publish did not change draft state'
        'PASS approved exact draft publishes once'

        # Lost PATCH response: unknown status, no automatic retry; a retry refuses duplicate.
        Set-ExactDraft
        $r = Run-Publish Publish 'patch-lost'
        Check ($r.Code -ne 0) 'lost PATCH should fail'
        Assert-CleanRun $r 'Publication status unknown' 'patch-lost'
        Check (@((Read-Calls) | Where-Object { $_ -match ' --method PATCH ' }).Count -eq 1) 'lost PATCH retried internally'
        Check ((Get-Content "$temp/release_draft" -Raw).Trim() -eq 'false') 'lost PATCH state'
        Remove-Item -LiteralPath "$temp/calls" -Force -ErrorAction SilentlyContinue
        $r = Run-Publish Publish 'normal'
        Check ($r.Code -ne 0) 'retry after publication should fail'
        Assert-CleanRun $r 'Release already published' 'duplicate'
        Check ((Count-Writes (Read-Calls)) -eq 0) 'duplicate publication wrote'
        'PASS lost PATCH status unknown and duplicate publication refused'

        # Fake PATCH hard failure also does not mutate draft and may be retried later.
        Set-ExactDraft
        $r = Run-Publish Publish 'patch-fail'
        Check ($r.Code -ne 0) 'failed PATCH should fail'
        Assert-CleanRun $r 'Publication status unknown' 'patch-fail'
        Check ((Get-Content "$temp/release_draft" -Raw).Trim() -eq 'true') 'failed PATCH mutated draft state'
        'PASS failed PATCH reports unknown without local mutation'

        # Least privilege and credentials out of logs.
        $joined = $allOutput -join "`n"
        Check ($joined -notmatch [regex]::Escape($secret)) 'credential leaked to output'
        $allCalls = if (Test-Path "$temp/calls") { Get-Content "$temp/calls" -Raw } else { '' }
        Check ($allCalls -notmatch [regex]::Escape($secret) -and $allCalls -notmatch 'auth token') 'credential or token command used'
        Check ($joined -notmatch '(?i)admin') 'script required admin permission'
        'PASS least privilege and credentials kept out of logs'
    } finally {
        Pop-Location
    }
} finally {
    $env:PATH = $oldPath
    if ($null -eq $oldToken) { Remove-Item Env:GH_TOKEN -ErrorAction SilentlyContinue } else { $env:GH_TOKEN = $oldToken }
    if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp -Recurse -Force }
}
