# Installs Miroar, turns its start with Windows on, removes it, installs it again: nothing may stay
# behind but the settings. For a throwaway computer (CI): it needs administrator rights.
param([Parameter(Mandatory)][string]$Setup, [Parameter(Mandatory)][string]$Exe)
$ErrorActionPreference = "Stop"

$installed = "$env:LOCALAPPDATA\Programs\Miroar\miroar.exe"
$settings = "$env:APPDATA\Miroar\host.toml"
$appKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Miroar"
$runKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"

function Check($what, $isRight) {
  if (-not $isRight) { throw "Failed: $what" }
  Write-Output "OK: $what"
}

function Run($file, $arguments) {
  $process = Start-Process $file -ArgumentList $arguments -Wait -PassThru
  Check "$(Split-Path $file -Leaf) $arguments" ($process.ExitCode -eq 0)
}

function StartEntry { (Get-ItemProperty $runKey).Miroar }

Run $Setup "/S"
Check "the installed executable is the built one" ((Get-FileHash $installed).Hash -eq (Get-FileHash $Exe).Hash)
Check "its signature is intact" ((Get-AuthenticodeSignature $installed).Status -ne "HashMismatch")
Check "Windows lists the app" ((Get-ItemProperty $appKey).DisplayVersion)

$staging = New-Item -ItemType Directory "$env:TEMP\miroar-test-staging"
Set-Content "$staging\host.toml" "port = 47311"
Run $installed "--install-service `"$staging`""
Check "the host starts with Windows" ((Get-Service MiroarHost).Status -eq "Running")
Set-ItemProperty $runKey Miroar "`"$env:ProgramFiles\Miroar\miroar.exe`" --hidden"

Run "$env:LOCALAPPDATA\Programs\Miroar\uninstall.exe" "/S"
Check "the service is gone" (-not (Get-Service MiroarHost -ErrorAction SilentlyContinue))
Check "the firewall rule is gone" (-not (Get-NetFirewallRule -DisplayName "Miroar host" -ErrorAction SilentlyContinue))
Check "the computer's files are gone" (-not (Test-Path "$env:ProgramData\Miroar"))
Check "the copy of the service is gone" (-not (Test-Path "$env:ProgramFiles\Miroar\miroar.exe"))
Check "the app is gone" (-not (Test-Path (Split-Path $installed)) -and -not (Test-Path $appKey))
Check "the start at sign-in is gone" (-not (StartEntry))
Check "the settings are the user's again" ((Get-Content $settings -Raw) -match "47311")

Run $Setup "/S"
Check "the start at sign-in is back" ((StartEntry) -eq "`"$installed`" --hidden")
Run "$env:LOCALAPPDATA\Programs\Miroar\uninstall.exe" "/S /DELETEAPPDATA"
Check "the settings are gone" (-not (Test-Path "$env:APPDATA\Miroar"))
