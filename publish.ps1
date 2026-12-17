# Builds the Rust B9.exe and installs it.
# Output: publish\B9.exe and C:\app\project b9\B9.exe (the desktop shortcut target).
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
Push-Location "$root\rust"
try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
} finally { Pop-Location }

$exe = "$root\rust\target\release\B9.exe"
New-Item -ItemType Directory -Force "$root\publish", 'C:\app\project b9' | Out-Null
if (Get-Process B9 -ErrorAction SilentlyContinue) { throw "Close B9 (tray > Exit) before publishing." }
Copy-Item $exe "$root\publish\B9.exe" -Force
Copy-Item $exe 'C:\app\project b9\B9.exe' -Force
Write-Host "Published $((Get-Item $exe).Length / 1MB -as [int]) MB to publish\ and C:\app\project b9\"
