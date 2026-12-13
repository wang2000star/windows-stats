# Only the temporary trust and MSIX deployment steps run elevated.
# Called by test-store.ps1 from the same Windows account.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Package,
    [Parameter(Mandatory)][ValidatePattern('^[A-F0-9]{64}$')][string]$Hash,
    [Parameter(Mandatory)][ValidatePattern('^[A-F0-9]{40}$')][string]$Thumb,
    [Parameter(Mandatory)][ValidatePattern('^[A-Za-z0-9.-]+$')][string]$Name,
    [Parameter(Mandatory)][string]$UserSid,
    [Parameter(Mandatory)][int]$ClientPid
)
$ErrorActionPreference = 'Stop'
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
if ($identity.User.Value -ne $UserSid) {throw 'Must elevate the same user'}
$dir = Split-Path -Parent $Package
$trust = "Cert:\LocalMachine\TrustedPeople\$Thumb"
$removePackage = $false
$removeTrust = $false
$code = 0
try {
    if ((Get-FileHash -LiteralPath $Package).Hash -ne $Hash) {throw 'MSIX hash mismatch'}
    if (Get-AppxPackage -AllUsers -Name $Name) {throw 'An installation already exists'}
    if (Test-Path -LiteralPath $trust) {throw 'Certificate already trusted'}
    if (Get-Service -Name PulseRustStoreSensors -ErrorAction SilentlyContinue) {throw 'Service exists'}
    $cert = (Get-AuthenticodeSignature -LiteralPath $Package).SignerCertificate
    if (!$cert -or $cert.Thumbprint -ne $Thumb -or $cert.NotAfter -gt (Get-Date).AddHours(2)) {
        throw 'Unexpected test signer'
    }
    $store = [Security.Cryptography.X509Certificates.X509Store]::new('TrustedPeople','LocalMachine')
    $store.Open('ReadWrite')
    try { $store.Add($cert); $removeTrust = $true } finally { $store.Close() }
    $signature = Get-AuthenticodeSignature -LiteralPath $Package
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Thumbprint -ne $Thumb) {
        throw "Signature validation failed: $($signature.Status)"
    }
    if ((Get-FileHash -LiteralPath $Package).Hash -ne $Hash) {throw 'MSIX changed'}
    Add-AppxPackage -Path $Package
    $removePackage = $true
    $installed = Get-AppxPackage -Name $Name
    if (!$installed -or $installed.Status -ne 'Ok') {throw 'Unexpected registration status'}
    $end = (Get-Date).AddMinutes(3)
    while ((Get-Date) -lt $end -and (Get-Process -Id $ClientPid -ErrorAction SilentlyContinue)) {
        if (Test-Path -LiteralPath "$dir\finished") {break}
        Start-Sleep -Milliseconds 500
    }
} catch {
    $code = 1
    $failure = $_.Exception.Message
} finally {
    try {
        if ($removePackage) {
            $packageInfo = Get-AppxPackage -Name $Name
            if ($packageInfo) {Remove-AppxPackage -Package $packageInfo.PackageFullName}
        }
    } catch { $code = 2; $failure = $_.Exception.Message }
    finally {
        if ($removeTrust -and (Test-Path -LiteralPath $trust)) {Remove-Item -LiteralPath $trust}
    }
}
if ($code) {Write-Error -Message $failure -ErrorAction Continue}
exit $code
