# The external project is the source of truth. Only copy library inputs.
param([string]$Source = (Join-Path $PSScriptRoot '..\..\MioUI'), [switch]$Check)
$ErrorActionPreference = 'Stop'
$sourceDir = (Resolve-Path -LiteralPath $Source).Path
$destination = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\packforge\vendor\mioui'))
$files = @('Cargo.toml','build.rs','build_icons.rs','res\ui.paths')
$files += Get-ChildItem -LiteralPath (Join-Path $sourceDir 'src') -Filter '*.rs' -Recurse -File | ForEach-Object { $_.FullName.Substring($sourceDir.Length + 1) }
foreach ($name in $files) {
    $from = Join-Path $sourceDir $name
    $to = Join-Path $destination $name
    if ((Test-Path -LiteralPath $to) -and (Get-FileHash -LiteralPath $to).Hash -eq (Get-FileHash -LiteralPath $from).Hash) { continue }
    if ($Check) { throw "Snapshot differs at $name" }
    $null = New-Item -ItemType Directory -Force -Path (Split-Path $to)
    Copy-Item -LiteralPath $from -Destination $to
}
Get-ChildItem -LiteralPath $destination -Recurse -File | ForEach-Object {
    $name = $_.FullName.Substring($destination.Length + 1)
    if ($name -notin $files) { throw "Review obsolete snapshot file $name" }
}
Write-Output "MioUI snapshot verified ($($files.Count) files)."
