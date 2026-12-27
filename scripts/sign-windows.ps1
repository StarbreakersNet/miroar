# Signs a file with Miroar's self-signed certificate, the same as the macOS app (CERT_PFX, in base64,
# and CERT_PASSWORD): the same publisher on every version. SmartScreen still warns, it only trusts
# certificates from a recognized authority. Without a usable certificate: a warning, no signature.
param([Parameter(Mandatory)][string]$File)
$ErrorActionPreference = "Stop"

if (-not $env:CERT_PFX) {
  Write-Output "::warning::CODE_SIGNING_CERTIFICATE secret missing: $File is not signed"
  exit 0
}
$pfx = Join-Path $env:RUNNER_TEMP miroar.pfx
[IO.File]::WriteAllBytes($pfx, [Convert]::FromBase64String($env:CERT_PFX))
$cert = [Security.Cryptography.X509Certificates.X509Certificate2]::new($pfx, $env:CERT_PASSWORD)
$eku = $cert.Extensions | Where-Object { $_ -is [Security.Cryptography.X509Certificates.X509EnhancedKeyUsageExtension] }
$canSign = $cert.HasPrivateKey -and ($eku.EnhancedKeyUsages | Where-Object Value -eq "1.3.6.1.5.5.7.3.3")
if (-not $canSign) {
  "Private key: $($cert.HasPrivateKey)"
  "Enhanced Key Usage: $(($eku.EnhancedKeyUsages | ForEach-Object FriendlyName) -join ', ')"
  Remove-Item $pfx
  Write-Output "::warning::CODE_SIGNING_CERTIFICATE has no private key or no Code Signing usage (see above): $File is not signed"
  exit 0
}
$signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" |
  Sort-Object FullName -Descending | Select-Object -First 1
& $signtool.FullName sign /f $pfx /p $env:CERT_PASSWORD /fd SHA256 `
  /tr http://timestamp.digicert.com /td SHA256 $File
$status = $LASTEXITCODE
Remove-Item $pfx
if ($status -ne 0) { exit $status }
Get-AuthenticodeSignature $File | Format-List SignerCertificate, Status
