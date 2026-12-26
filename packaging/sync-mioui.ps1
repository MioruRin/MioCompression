# The external project is the source of truth. Only copy library inputs.
param([string]$Source = (Join-Path $PSScriptRoot '..\..\MioUI'), [switch]$Check, [switch]$RetireObsolete)
$ErrorActionPreference = 'Stop'
$sourceDir = (Resolve-Path -LiteralPath $Source).Path
$destination = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\packforge\vendor\mioui'))
# This product owns the build-input selection. Never recursively import other hosts.
$selection = Join-Path $PSScriptRoot 'mioui-desktop.inputs'
$files = @(Get-Content -LiteralPath $selection | ForEach-Object {
    if ($_ -notmatch '^(?:[a-zA-Z0-9_-]+/)*[a-zA-Z0-9_-]+\.(?:rs|paths|toml)$' -or
        ($_ -like 'extensions/*' -and $_ -notlike 'extensions/windows/*')) {
        throw "Invalid MioUI input: $_"
    }
    $_.Replace('/','\')
})
if ($files.Count -eq 0 -or ($files | Sort-Object -Unique).Count -ne $files.Count) { throw "Empty or duplicate MioUI inputs" }
foreach ($name in $files) {
    if (!(Test-Path -LiteralPath (Join-Path $sourceDir $name) -PathType Leaf)) { throw "Missing source $name" }
}
$backup = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot ("..\dist\_archive\experiments\mioui-retired\" + [guid]::NewGuid())))
$previous = @{}
$ledger = Join-Path $destination '..\mioui.sha256'
if (Test-Path -LiteralPath $ledger) {
    foreach ($line in (Get-Content -LiteralPath $ledger)) {
        if ($line -match '^([A-Fa-f0-9]{64})  (.+)$') { $previous[$Matches[2].Replace('/','\')] = $Matches[1] }
    }
}
$obsolete = @(Get-ChildItem -LiteralPath $destination -Recurse -File | Where-Object { $_.FullName.Substring($destination.Length+1) -notin $files })
foreach ($item in $obsolete) {
    $name = $item.FullName.Substring($destination.Length+1)
    if ($Check -or !$RetireObsolete -or $item.LinkType -or $item.Extension -notin @('.rs','.paths')) { throw "Review obsolete snapshot file $name" }
    # Untracked optional files copied during a prior sync may be retired only
    # if the previous ledger AND an unchanged upstream copy prove their origin.
    $upstream = Join-Path $sourceDir $name
    if ($previous.ContainsKey($name) -and (Test-Path -LiteralPath $upstream -PathType Leaf) -and
        (Get-FileHash -LiteralPath $item.FullName).Hash -eq (Get-FileHash -LiteralPath $upstream).Hash) {
        $bytes = [Text.Encoding]::UTF8.GetBytes([IO.File]::ReadAllText($item.FullName).Replace("`r`n","`n"))
        $digest = [Security.Cryptography.SHA256]::Create()
        try { $hex = [BitConverter]::ToString($digest.ComputeHash($bytes)).Replace('-','') } finally { $digest.Dispose() }
        if ($previous[$name] -eq $hex) { continue }
    }
    git -C $destination ls-files --error-unmatch -- $name | Out-Null
    if ($LASTEXITCODE) { throw "Untracked snapshot file $name" }
    git -C $destination diff --quiet HEAD -- $name
    if ($LASTEXITCODE) { throw "Modified snapshot file $name" }
}
foreach ($item in $obsolete) {
    $target = [IO.Path]::GetFullPath((Join-Path $backup $item.FullName.Substring($destination.Length+1)))
    if (!$target.StartsWith($backup+'\') -or !$item.FullName.StartsWith($destination+'\')) { throw 'Unexpected path' }
    $null = New-Item -ItemType Directory -Force -Path (Split-Path $target)
    $hash = (Get-FileHash -LiteralPath $item.FullName).Hash
    Move-Item -LiteralPath $item.FullName -Destination $target
    if ($hash -ne (Get-FileHash -LiteralPath $target).Hash) { throw 'Backup mismatch' }
    [PSCustomObject]@{Source=$item.FullName;Backup=$target;SHA256=$hash} | Export-Csv -LiteralPath (Join-Path $backup 'moves.csv') -Append
}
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
# Record the upstream inputs, normalized only for Git's line-ending conversion.
$sha = [Security.Cryptography.SHA256]::Create()
try {
    $entries = foreach ($name in ($files | Sort-Object)) {
        $bytes = [IO.File]::ReadAllBytes((Join-Path $sourceDir $name))
        $normalized = [Text.Encoding]::UTF8.GetString($bytes).Replace("`r`n","`n")
        $hash = [BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($normalized))).Replace('-','').ToLowerInvariant()
        "$hash  $($name.Replace('\','/'))"
    }
} finally { $sha.Dispose() }
if ($Check) {
    if (!(Test-Path -LiteralPath $ledger) -or (Compare-Object $entries (Get-Content -LiteralPath $ledger))) { throw "MioUI source ledger is out of date" }
} else {
    [IO.File]::WriteAllLines($ledger, [string[]]$entries, [Text.UTF8Encoding]::new($false))
}
Write-Output "MioUI snapshot verified ($($files.Count) files)."
