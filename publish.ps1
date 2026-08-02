# publish.ps1 — produces a single self-contained B9.exe in b9\publish
param(
    [ValidateSet('framework', 'selfcontained')]
    [string]$Mode = 'framework'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSCommandPath
$proj = Join-Path $root 'src\B9\B9.csproj'
$out = Join-Path $root 'publish'

# regenerate the icon so it always matches the source of truth
& (Join-Path $root 'tools\make-icon.ps1')

$common = @(
    '-c', 'Release',
    '-r', 'win-x64',
    '-o', $out,
    '-p:PublishSingleFile=true',
    '-p:PublishReadyToRun=true',
    '-p:IncludeNativeLibrariesForSelfExtract=true',
    '-p:DebugType=none',
    '--nologo'
)

if ($Mode -eq 'selfcontained') {
    # ~160 MB, runs on any Windows 10/11 x64 with no .NET installed
    dotnet publish $proj @common --self-contained true
}
else {
    # ~2 MB, requires the .NET 8 Desktop Runtime
    dotnet publish $proj @common --self-contained false
}

Write-Host ""
Write-Host "Published to: $out"
Write-Host "B9 requests administrator rights on launch (needed so SendInput can reach elevated windows)."
