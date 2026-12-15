# Remove the Spire Windows service.
# Run elevated.
$ErrorActionPreference = 'Stop'
sc.exe stop Spire 2>$null
sc.exe delete Spire
Remove-Item "$env:SystemRoot\System32\spire-service.exe" -Force -ErrorAction SilentlyContinue
Write-Host "Spire service removed."
