# BD2 latency PoC runner: builds (if needed) and runs the 3-way benchmark.
# The screen flashes colors fullscreen for ~40s per round — don't move the
# mouse or type during a round.
param(
    [int]$Stimuli = 40,
    [int]$Seconds = 45
)
$ErrorActionPreference = "Stop"
$exe = "$PSScriptRoot\target\release\bd2-poc.exe"
if (-not (Test-Path $exe)) {
    Push-Location $PSScriptRoot
    cargo build --release
    Pop-Location
}
$outDir = "$PSScriptRoot\out"
New-Item -ItemType Directory -Force $outDir | Out-Null
$ahk = "$env:USERPROFILE\scoop\apps\autohotkey\current\v2\AutoHotkey64.exe"

Write-Host "== Round 1/3: AHK PixelSearch baseline =="
Start-Process $exe -ArgumentList "scene $Stimuli `"$outDir\scene_ahk.csv`"" | Out-Null
Start-Process $ahk -ArgumentList "`"$PSScriptRoot\baseline.ahk`"","$Seconds","`"$outDir\ahk.csv`"" | Out-Null
$waited = 0
while (-not (Test-Path "$outDir\ahk.csv.done") -and $waited -lt ($Seconds * 2)) {
    Start-Sleep -Milliseconds 500
    $waited += 0.5
}
& $exe analyze "$outDir\scene_ahk.csv" "$outDir\ahk.csv"

Write-Host "`n== Round 2/3: Rust GDI (same pipeline, compiled) =="
Start-Process $exe -ArgumentList "scene $Stimuli `"$outDir\scene_gdi.csv`"" | Out-Null
& $exe detect-gdi $Seconds "$outDir\gdi.csv"
& $exe analyze "$outDir\scene_gdi.csv" "$outDir\gdi.csv"

Write-Host "`n== Round 3/3: Rust DXGI Desktop Duplication =="
Start-Process $exe -ArgumentList "scene $Stimuli `"$outDir\scene_dxgi.csv`"" | Out-Null
& $exe detect-dxgi $Seconds "$outDir\dxgi.csv"
& $exe analyze "$outDir\scene_dxgi.csv" "$outDir\dxgi.csv"
