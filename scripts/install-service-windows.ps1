# Install the Spire Windows service.
# Run elevated: powershell -ExecutionPolicy Bypass -File scripts\install-service-windows.ps1 C:\path\to\spire-service.exe
param(
  [Parameter(Mandatory=$true)][string]$BinaryPath
)

$ErrorActionPreference = 'Stop'
$ServiceName = 'Spire'
$DataDir = "$env:ProgramData\Spire"

New-Item -ItemType Directory -Force -Path $DataDir | Out-Null
Copy-Item $BinaryPath "$env:SystemRoot\System32\spire-service.exe" -Force

$env:SPIRE_DATA_DIR = $DataDir
# sc.exe can't set env vars directly; the service reads SPIRE_DATA_DIR or
# defaults to ProgramData\Spire on Windows.

sc.exe create $ServiceName binPath= "$env:SystemRoot\System32\spire-service.exe" start= auto
sc.exe description $ServiceName "Spire DNS protection service"
sc.exe failure $ServiceName reset= 86400 actions= restart/5000/restart/10000/restart/30000
sc.exe start $ServiceName
Write-Host "Spire service installed and started."
