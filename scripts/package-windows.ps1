# Requires Windows x64, a Rust MSVC toolchain, and Node.js/npm for the installer tooling.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Push-Location -LiteralPath $root
try {
    if ($env:OS -ne 'Windows_NT' -or $env:PROCESSOR_ARCHITECTURE -ne 'AMD64') {
        throw 'Build this Windows x64 package on a Windows x64 host with the MSVC Rust toolchain.'
    }
    $config = Get-Content -LiteralPath 'src-tauri\tauri.conf.json' -Raw | ConvertFrom-Json
    $version = [string] $config.version
    if ($version -notmatch '^[0-9]+\.[0-9]+\.[0-9]+$') { throw 'Unexpected app version.' }
    if (!(Select-String -LiteralPath 'src-tauri\Cargo.toml' -Pattern ('^version\s*=\s*"' + [regex]::Escape($version) + '"\s*$') -Quiet)) {
        throw 'Cargo and Tauri versions disagree.'
    }

    cargo build --manifest-path src-tauri/Cargo.toml --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Rust release build failed.' }
    npx.cmd --yes --package=@tauri-apps/cli@2.13.0 -- tauri bundle --bundles nsis --ci --no-sign --no-binary-patching
    if ($LASTEXITCODE -ne 0) { throw 'Windows installer build failed.' }
    $exe = 'src-tauri\target\release\coursemanager.exe'
    $installer = "src-tauri\target\release\bundle\nsis\CourseManager_$($version)_x64-setup.exe"
    $name = "CourseManager-$version-Windows-x64"
    $dist = Join-Path $root "release\$version"
    $portable = Join-Path $dist $name
    New-Item -ItemType Directory -Path $portable -Force | Out-Null
    Copy-Item -LiteralPath $exe -Destination (Join-Path $portable 'CourseManager.exe') -Force
    $outInstaller = Join-Path $dist "$name-Setup.exe"
    Copy-Item -LiteralPath $installer -Destination $outInstaller -Force
    $outZip = Join-Path $dist "$name-Portable.zip"
    Compress-Archive -LiteralPath (Join-Path $portable 'CourseManager.exe') -DestinationPath $outZip -Force
    $lines = foreach ($artifact in @($outInstaller, $outZip)) {
        (Get-FileHash -LiteralPath $artifact -Algorithm SHA256).Hash.ToLowerInvariant() + '  ' + [IO.Path]::GetFileName($artifact)
    }
    [IO.File]::WriteAllLines((Join-Path $dist 'SHA256SUMS.txt'), [string[]]$lines, [Text.UTF8Encoding]::new($false))
    Get-ChildItem -LiteralPath $dist -File | Select-Object Name, Length
} finally {
    Pop-Location
}
