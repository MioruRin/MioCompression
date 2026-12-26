# 构建 MioCompression 安装包与便携包
# 用法：powershell -ExecutionPolicy Bypass -File packaging\build.ps1 [-SkipBuild]
#   产物：dist\MioCompression-Setup.exe、dist\MioCompression-Portable.zip

param([switch]$SkipBuild)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"

if (-not $SkipBuild) {
    Push-Location (Join-Path $root "packforge")
    try { cargo build --release --locked; if ($LASTEXITCODE) { throw "主程序构建失败" } } finally { Pop-Location }
    Push-Location (Join-Path $root "menu")
    try { cargo build --release --locked; if ($LASTEXITCODE) { throw "右键菜单组件构建失败" } } finally { Pop-Location }
}

$exe = Join-Path $root "packforge\target\release\MioCompression.exe"
$dll = Join-Path $root "menu\target\release\MioCompressionMenu.dll"
foreach ($f in @($exe, $dll)) {
    if (-not (Test-Path $f)) { throw "缺少构建产物：$f" }
}

& (Join-Path $PSScriptRoot "check-ui-package.ps1") -Binaries

# Inno Setup 7 可能装在用户目录，也可能装在 Program Files
$iscc = @(
    (Join-Path $env:LOCALAPPDATA "Programs\Inno Setup 7\ISCC.exe"),
    (Join-Path ${env:ProgramFiles(x86)} "Inno Setup 7\ISCC.exe"),
    (Join-Path $env:ProgramFiles "Inno Setup 7\ISCC.exe")
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $iscc) {
    throw "找不到 ISCC.exe，请先安装 Inno Setup 7：winget install JRSoftware.InnoSetup.7"
}

$dist = Join-Path $root "dist"
New-Item -ItemType Directory -Force $dist | Out-Null

$manifest = Get-Content (Join-Path $root "packforge\Cargo.toml") -Raw -Encoding UTF8
if ($manifest -notmatch '(?m)^version\s*=\s*"([0-9]+\.[0-9]+\.[0-9]+)"') { throw "Missing release version" }
$version = $Matches[1]
& $iscc "/DAppVersion=$version" (Join-Path $PSScriptRoot "MioCompression.iss")
if ($LASTEXITCODE) { throw "ISCC 打包失败" }

# 便携包：exe + 菜单组件 + 清单图标，右键菜单走应用内「安装」按钮
$zip = Join-Path $dist "MioCompression-Portable.zip"
$stage = Join-Path $env:TEMP ("miocompression-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force (Join-Path $stage "menu") | Out-Null
New-Item -ItemType Directory -Force (Join-Path $stage "res") | Out-Null
New-Item -ItemType Directory -Force (Join-Path $stage "licenses") | Out-Null
Copy-Item $exe $stage -Force
Copy-Item (Join-Path $root "packforge\native\x64\7z.dll") $stage -Force
Copy-Item (Join-Path $root "packforge\native\LICENSE-7-Zip.txt") (Join-Path $stage "licenses") -Force
Copy-Item $dll (Join-Path $stage "menu") -Force
foreach ($icon in @("StoreLogo.png", "Square150x150Logo.png", "Square44x44Logo.png", "miocompression.ico")) {
    Copy-Item (Join-Path $root ("packforge\res\" + $icon)) (Join-Path $stage "res") -Force
}
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip -CompressionLevel Optimal -Force
Remove-Item $stage -Recurse -Force

$assets = @($zip, (Join-Path $dist "MioCompression-Setup.exe"))
$assets | ForEach-Object {
    $hash = (Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $(Split-Path $_ -Leaf)"
} | Set-Content (Join-Path $dist "SHA256SUMS.txt") -Encoding ASCII
Get-Item -LiteralPath $assets | Select-Object Name, @{n = "MB"; e = { [math]::Round($_.Length / 1MB, 1) } }
