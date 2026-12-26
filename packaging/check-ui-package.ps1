# Check the real, resolved release feature sets. A lockfile can include inactive targets.
param([switch]$Binaries)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
function Test-MioFeatureSet([string]$Project, [string]$Core, [string]$Services) {
    $manifest = Join-Path $root "$Project/Cargo.toml"
    $tree = @(cargo tree --locked --manifest-path $manifest --edges normal --prefix none --format '{p}|{f}')
    if ($LASTEXITCODE) { throw "Cannot check $manifest" }
    $expect = @{ 'mioui' = $Core; 'mioui-windows' = $Services; 'mio-platform' = $Services }
    $seen = @{}
    foreach ($line in $tree) {
        if ($line -notmatch '^(mioui(?:-[\w-]+)?|mio-platform) v[^|]+\|([^ ]*)') { continue }
        $crate = $Matches[1]
        $enabled = ($Matches[2].Split(',') | Sort-Object) -join ','
        if (!$expect.ContainsKey($crate) -or $enabled -ne $expect[$crate]) {
            throw "Unexpected UI features for $Project / $crate [$enabled]"
        }
        $seen[$crate] = $true
    }
    if ($seen.Count -ne $expect.Count) { throw "Missing desktop dependencies in $Project" }
    Write-Output "$Project MioUI [$Core] Windows [$Services]"
}
Test-MioFeatureSet 'packforge' 'desktop,illustrations,reorder,sliders,windows-d2d' 'backdrop,file-drag,file-drop'
Test-MioFeatureSet 'packforge/sfx' 'desktop,windows-d2d' ''

# No directory wildcards or implicit resources in the installer payload.
$payload = @('AppExe','7z.dll','LICENSE-7-Zip.txt','MioCompressionMenu.dll','StoreLogo.png',
             'Square150x150Logo.png','Square44x44Logo.png','miocompression.ico')
$sources = @(Get-Content -LiteralPath (Join-Path $PSScriptRoot 'MioCompression.iss') |
    Where-Object { $_ -match '^\s*Source:' } | ForEach-Object {
        if ($_ -notmatch '^\s*Source:\s*"([^"]+)"') { throw "Invalid installer source: $_" }
        $path = $Matches[1]
        if ($path -match '[*?]|vendor|extensions|examples|gallery|android') { throw "Unexpected payload $path" }
        if ($path -eq '{#AppExe}') { 'AppExe' } else { Split-Path -Leaf $path }
    })
if (Compare-Object $payload $sources) { throw "Unexpected installer files: $sources" }
if ($Binaries) {
    $menu = Join-Path $root 'menu/target/release/MioCompressionMenu.dll'
    if (Test-Path -LiteralPath $menu) {
        $menuImage = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($menu))
        if ($menuImage -match '(?:VCRUNTIME|MSVCP)\d+(?:_\d+)?\.dll') {
            throw "Unexpected VC runtime dependency. Rebuild the menu DLL from the menu directory."
        }
    }
    foreach ($exe in @('packforge/target/release/MioCompression.exe','packforge/sfx/target/release/mio-sfx.exe')) {
        $path = Join-Path $root $exe
        # Map every byte to a distinct UTF-16 code point, including values >= 128.
        $bytes = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($path))
        $image = $bytes
        if ($image -cmatch 'MIO_(RENDER_PROBE|SCREENSHOT_TO|SFX_SAMPLE|TASKSHOT|LIVE_INPUT)') {
            throw "Test instrumentation found in $exe. Rebuild the ordinary release."
        }
        if ($exe -like '*/mio-sfx.exe') {
            # The Shell entry point itself can be imported by ordinal.
            if ($image.Contains('DoDragDrop') -or $image.Contains('SHCreateShellItemArrayFromIDLists')) {
                throw "Unexpected outbound drag service in $exe"
            }
            if ($mainBytes.IndexOf($bytes, [StringComparison]::Ordinal) -lt 0) {
                throw "Embedded SFX differs from the verified standalone release"
            }
        } else {
            $mainBytes = $bytes
        }
    }
}
