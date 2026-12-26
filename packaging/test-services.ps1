# Run the same locked headless checks in CI and before a release.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Push-Location (Join-Path $PSScriptRoot '../packforge')
try {
    foreach ($package in 'file-ports', 'services', 'sfx/service') {
        $manifest = "$package/Cargo.toml"
        cargo fmt --manifest-path $manifest -- --check
        if ($LASTEXITCODE) { throw "$package formatting failed" }
        cargo clippy --manifest-path $manifest --locked --target-dir target --all-targets --all-features -- -D warnings
        if ($LASTEXITCODE) { throw "$package lint failed" }
        cargo test --manifest-path $manifest --locked --target-dir target --all-features
        if ($LASTEXITCODE) { throw "$package tests failed" }
    }
} finally { Pop-Location }
