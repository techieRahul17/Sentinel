# Check for Administrator privileges
if (-NOT ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole] "Administrator")) {
    Write-Warning "This script requires Administrator privileges. Please run as Administrator."
    Exit
}

$ErrorActionPreference = "Stop"

$InstallDir = "C:\Sentinel"
$ServiceName = "SentinelClient"
$ClientSourceDir = "$PSScriptRoot\client\poc-rust"
$ClientExeName = "sentinel-client.exe" # Cargo.toml name is sentinel-client? Need to check. Default binary name is usually package name.

# Cargo.toml says name="sentinel-client"
# So binary is sentinel-client.exe

Write-Host "Building Sentinel Client..."
Push-Location $ClientSourceDir
cargo build --release
if ($LASTEXITCODE -ne 0) {
    Write-Error "Build failed."
    Pop-Location
    Exit
}
Pop-Location

# Create installation directory
if (-not (Test-Path $InstallDir)) {
    New-Item -ItemType Directory -Path $InstallDir | Out-Null
    Write-Host "Created directory $InstallDir"
}

# Stop and remove existing service if present
$service = Get-Service -Name $ServiceName -ErrorAction SilentlyContinue
if ($service) {
    Write-Host "Stopping existing service..."
    Stop-Service -Name $ServiceName -Force
    
    Write-Host "Removing existing service..."
    sc.exe delete $ServiceName
    Start-Sleep -Seconds 2 # Wait for deletion
}

# Copy files
Write-Host "Copying files..."
Copy-Item "$ClientSourceDir\target\release\$ClientExeName" -Destination "$InstallDir\$ClientExeName" -Force
Copy-Item "$ClientSourceDir\config.toml" -Destination "$InstallDir\config.toml" -Force

# Create IPC Directory and set permissions
$IpcDir = "C:\ProgramData\Sentinel"
if (-not (Test-Path $IpcDir)) {
    New-Item -ItemType Directory -Path $IpcDir | Out-Null
    Write-Host "Created directory $IpcDir"
}

# Grant Full Control to Everyone for IPC socket access (POC only)
# icacls is reliable for this
Write-Host "Setting permissions for $IpcDir..."
icacls $IpcDir /grant "Everyone:(OI)(CI)F" /T


# Create Service
Write-Host "Registering Service..."
# Use sc.exe for creating service because New-Service in older PowerShell versions can be finicky with arguments, but New-Service is cleaner if available.
# Let's use New-Service for clarity, or sc.exe for robustness.
# sc.exe create SentinelClient binPath= "C:\Sentinel\sentinel-client.exe" start= auto

$binPath = "$InstallDir\$ClientExeName"
New-Service -Name $ServiceName -BinaryPathName $binPath -DisplayName "Sentinel Client Service" -StartupType Automatic -Description "Sentinel Client Monitoring Service"

# Start Service
Write-Host "Starting Service..."
Start-Service -Name $ServiceName

Write-Host "Installation Complete!"
Write-Host "Logs are located at $InstallDir\sentinel.log"
