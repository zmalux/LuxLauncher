# Makes the installer and the update packages of publish/ in the folder Out.
param([string]$Version, [string]$Out, [string]$Notes)
$ErrorActionPreference = 'Stop'
$more = if ($Notes) { '--releaseNotes', $Notes } else { @() }
tools/vpk pack -u LuxLauncher.App -v $Version -p publish -e LuxLauncher.exe --packTitle LuxLauncher --packAuthors zmalux `
  -i launcher/assets/LuxLauncher.ico -s launcher/assets/installer.png --splashProgressColor '#B98AFF' @more -o $Out
if ($LASTEXITCODE) { throw "vpk stopped with code $LASTEXITCODE" }
