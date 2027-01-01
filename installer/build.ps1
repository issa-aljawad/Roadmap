# Builds Roadmap's Windows installer: dist\Roadmap-<version>-windows-x64-setup.exe
# Needs Rust (MSVC) and Inno Setup 7 (https://jrsoftware.org/isinfo.php). The first build
# downloads WinUI from NuGet.
param([string]$Iscc)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot

if (-not $Iscc) {
    $Iscc = @("$env:LOCALAPPDATA\Programs", $env:ProgramFiles, ${env:ProgramFiles(x86)}) |
        ForEach-Object { "$_\Inno Setup 7\ISCC.exe" } | Where-Object { Test-Path $_ } |
        Select-Object -First 1
}
if (-not $Iscc) { throw 'Inno Setup 7 is missing. Install it, or pass -Iscc <path to ISCC.exe>.' }

# In a folder of its own: everything beside the exe goes into the installer.
cargo build --release -p roadmap --features self-contained `
    --manifest-path "$root\Cargo.toml" --target-dir "$root\target\installer"
if ($LASTEXITCODE) { throw 'The build failed.' }
& $Iscc /Q "$PSScriptRoot\roadmap.iss"
if ($LASTEXITCODE) { throw 'The installer could not be made.' }
Get-Item "$root\dist\*-setup.exe" | ForEach-Object {
    '{0}  {1:N1} MB' -f $_.FullName, ($_.Length / 1MB)
}
