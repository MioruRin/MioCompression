#requires -Version 7.4
[CmdletBinding(DefaultParameterSetName='Build')]
param(
    [Parameter(ParameterSetName='Verify')][switch]$VerifyOnly,
    [Parameter(ParameterSetName='Build')][switch]$UploadDraft
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = Split-Path -Parent $PSScriptRoot
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
$originalProfile = $env:APPDATA
$originalLocal = $env:LOCALAPPDATA
Push-Location $root
try {
    $manifest = Get-Content packforge/Cargo.toml -Raw
    if ($manifest -notmatch '(?m)^version\s*=\s*"(\d+\.\d+\.\d+)"') { throw 'Missing version' }
    $version = $Matches[1]
    $tag = "v$version"
    $out = "$root/dist/$version"
    $names = @('MioCompression-Setup.exe','MioCompression-Portable.zip','SHA256SUMS.txt')
    $assets = $names | ForEach-Object { Join-Path "$root/dist" $_ }
    if ($UploadDraft) {
        $repo = 'MioruRin/MioCompression'
        $head = git rev-parse HEAD
        if (git status --porcelain --untracked-files=all -- packforge menu packaging CHANGELOG.md .github) { throw 'Uncommitted release inputs' }
        $remote = gh api "repos/$repo/commits/main" --jq .sha
        if (!$head -or $remote -ne $head) { throw 'Push HEAD to main first' }
    }
    if (!$VerifyOnly) {
        python "$PSScriptRoot/check-boundaries.py"
        & "$PSScriptRoot/test-services.ps1"
        cargo fmt --manifest-path packforge/platform/Cargo.toml -- --check
        cargo fmt --manifest-path packforge/sfx/Cargo.toml -- --check
        cargo test --manifest-path packforge/platform/Cargo.toml --locked --target-dir packforge/target
        cargo test --manifest-path packforge/sfx/Cargo.toml --locked --all-features
        foreach ($crate in 'packforge','menu') {
            Push-Location $crate
            try {
                cargo fmt -- --check
                cargo check --locked --all-targets --all-features
                cargo clippy --locked --all-targets --all-features -- -D warnings
                if ($crate -eq 'packforge') {
                    cargo test --locked --bins
                    cargo test --locked --bins --features shot
                } else { cargo test --locked }
            } finally { Pop-Location }
        }
        & "$PSScriptRoot/build.ps1"
    }
    $sums = Get-Content -LiteralPath $assets[2]
    $installerVersion = (Get-Item -LiteralPath $assets[0]).VersionInfo.FileVersion.Trim()
    if ($installerVersion -notin @($version, "$version.0")) { throw "Installer version mismatch $installerVersion" }
    if ($sums.Count -ne 2) { throw 'Invalid checksum manifest' }
    foreach ($file in $assets[0..1]) {
        $line = (Get-FileHash -LiteralPath $file).Hash + '  ' + (Split-Path $file -Leaf)
        if ($line -notin $sums) { throw "Checksum mismatch $file" }
    }
    $work = (New-Item -ItemType Directory "$out/verify-$([guid]::NewGuid())" -Force).FullName
    $portable = "$work/portable"
    Expand-Archive -LiteralPath $assets[1] -DestinationPath $portable
    foreach ($file in 'MioCompression.exe','7z.dll','menu/MioCompressionMenu.dll','licenses/LICENSE-7-Zip.txt','res/miocompression.ico','res/Square44x44Logo.png','res/Square150x150Logo.png','res/StoreLogo.png') {
        if (!(Test-Path -LiteralPath "$portable/$file" -PathType Leaf)) { throw "Missing $file" }
    }
    if (!$VerifyOnly) {
        $files = @{'MioCompression.exe'='packforge/target/release/MioCompression.exe';'menu/MioCompressionMenu.dll'='menu/target/release/MioCompressionMenu.dll';'7z.dll'='packforge/native/x64/7z.dll'}
        foreach ($file in $files.Keys) {
            if ((Get-FileHash $files[$file]).Hash -ne (Get-FileHash "$portable/$file").Hash) { throw "Build mismatch $file" }
        }
    }
    $env:APPDATA = (New-Item -ItemType Directory "$work/roaming").FullName
    $env:LOCALAPPDATA = (New-Item -ItemType Directory "$work/local").FullName
    foreach ($flag in '--version','--selftest','--jobtest') {
        $log = "$work/$flag.log"
        $p = Start-Process "$portable/MioCompression.exe" -ArgumentList $flag -WorkingDirectory $portable -WindowStyle Hidden -PassThru -Wait -RedirectStandardOutput $log
        $output = Get-Content $log -Raw
        if ($p.ExitCode -or !$output) { throw "$flag failed. See $log" }
        if ($flag -eq '--version' -and $output.Trim() -ne "MioCompression $version") { throw "Wrong version $output" }
        Write-Host "$flag OK"
    }
    $env:APPDATA = $originalProfile
    $env:LOCALAPPDATA = $originalLocal
    Copy-Item -LiteralPath $assets -Destination $out -Force
    if ($UploadDraft) {
        $pattern = '(?ms)^## \[?' + [regex]::Escape($version) + '(?=[\] ])[^\r\n]*\r?\n(.+?)(?=^## |\z)'
        if ((Get-Content CHANGELOG.md -Raw) -notmatch $pattern) { throw 'Missing release notes' }
        $notes = $Matches[1].Trim()
        $hash = (Get-FileHash -LiteralPath $assets[0]).Hash.ToLowerInvariant()
        Set-Content "$work/notes.md" "$notes`n`n**MioCompression-Setup.exe** (Windows x64)`n`nSHA-256 ``$hash``" -Encoding utf8
        gh release create $tag $assets[0] --repo $repo --target $head --title "MioCompression $tag" --notes-file "$work/notes.md" --draft
        gh release download $tag --repo $repo --dir "$work/download" --pattern $names[0]
        if ((Get-FileHash "$work/download/$($names[0])").Hash -ne $hash) { throw "Installer upload mismatch" }
    }
    Write-Host "Verified $tag in $out"
} finally {
    $env:APPDATA = $originalProfile
    $env:LOCALAPPDATA = $originalLocal
    Pop-Location
}
