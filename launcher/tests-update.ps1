# Installs the last published version and takes it to this one, and from this one to the next, as a player's PC would.
param([string]$Setup, [string]$Packages, [string]$Next, [string]$Version, [string]$NextVersion)
$ErrorActionPreference = 'Stop'
$folder = "$env:LOCALAPPDATA\LuxLauncher.App"
$program = "$folder\current\LuxLauncher.exe"
$env:LUXLAUNCHER_UPDATES = $Packages

function Installed { ([xml](Get-Content "$folder\current\sq.version")).package.metadata.version }
function Update-To($wanted) {
  $p = Start-Process $program -PassThru
  $file = "$folder\packages\LuxLauncher.App-$wanted-full.nupkg"
  foreach ($i in 1..120) { if (Test-Path $file) { break }; Start-Sleep -Milliseconds 500 }
  if (!(Test-Path $file)) { throw "$wanted was not downloaded" }
  Start-Sleep 4
  $p.Refresh(); [void]$p.CloseMainWindow()
  if (!$p.WaitForExit(15000)) { throw 'the launcher did not close' }
  foreach ($i in 1..80) { try { if ((Installed) -eq $wanted) { break } } catch {}; Start-Sleep -Milliseconds 500 }
  if ((Installed) -ne $wanted) { throw "still on $(Installed)" }
  Get-Process Update -ErrorAction SilentlyContinue | Wait-Process -Timeout 30
  Write-Host "PASS updated to $wanted"
}

Start-Process $Setup '--silent' -Wait
foreach ($i in 1..60) { if (Test-Path $program) { break }; Start-Sleep -Milliseconds 500 }
Get-Process LuxLauncher -ErrorAction SilentlyContinue | Stop-Process
Write-Host "installed $(Installed)"
Update-To $Version
Copy-Item "$Next\*" $Packages -Force
Update-To $NextVersion
$p = Start-Process $program -PassThru
Start-Sleep 6; $p.Refresh()
if ($p.HasExited -or $p.MainWindowTitle -ne 'LuxLauncher') { throw 'the new version did not open' }
Write-Host 'PASS the new version opens'
Stop-Process $p
Get-ChildItem "$folder\current" | Format-Table Name, Length | Out-String | Write-Host
