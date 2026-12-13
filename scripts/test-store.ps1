#Requires -Version 7
# Test ONLY a clean, local MSIX installation. No permanent certificate or key.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Package,[string]$Identity = 'target\store-identity.json')
$ErrorActionPreference='Stop'
$me = [Security.Principal.WindowsIdentity]::GetCurrent()
if ([Security.Principal.WindowsPrincipal]::new($me).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run from an ordinary PowerShell 7 shell. Only installation and cleanup need elevation.'
}
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
$meta = Get-Content -Raw -LiteralPath $Identity | ConvertFrom-Json
if ($meta.Name -notmatch '^[A-Za-z0-9.-]+\.PulseMetrics$' -or $meta.Publisher -notmatch '^CN=[A-Fa-f0-9-]{36}$') {throw 'Invalid identity'}
if (Get-AppxPackage -Name $meta.Name) {throw 'Existing installation, aborting'}
if (Get-Process -Name PulseMetrics -ErrorAction SilentlyContinue) {throw 'PulseMetrics is already running'}
if ((Get-AuthenticodeSignature -LiteralPath $Package).Status -ne 'NotSigned') { throw 'Expected an unsigned package' }
$original = (Get-FileHash -LiteralPath $Package).Hash
$signTool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" |
    Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
if (!$signTool) {throw 'Windows SDK SignTool required'}
cargo test --features store --locked --offline --no-run
if ($LASTEXITCODE) {throw 'Build tests first'}
$dir = New-Item -Type Directory -Path "target\install-test-$([guid]::NewGuid().ToString('N'))"
$copy = Join-Path $dir 'test.msix'
Copy-Item -LiteralPath $Package -Destination $copy
$cert = New-SelfSignedCertificate -Type Custom -Subject $meta.Publisher -KeyUsage DigitalSignature -KeyExportPolicy NonExportable -KeyLength 2048 -HashAlgorithm SHA256 -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddHours(1) -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3','2.5.29.19={text}')
$thumb = $cert.Thumbprint
try {
    & $signTool.FullName sign /fd SHA256 /sha1 $thumb $copy
    if ($LASTEXITCODE) {throw 'Local signing failed'}
} finally { Remove-Item -LiteralPath "Cert:\CurrentUser\My\$thumb" -DeleteKey }
"Test signer $thumb, private key removed"
$hash = (Get-FileHash -LiteralPath $copy).Hash
$portable = Join-Path $PWD '发布\Pulse-Rust\Pulse-Rust.exe'
$running = Get-Process -Name Pulse-Rust -ErrorAction SilentlyContinue | Where-Object Path -eq $portable
$restart=$false
try {
    $arguments = "-NoProfile -NonInteractive -File ""$PSScriptRoot\test-store-admin.ps1"" -Package ""$copy"" -Hash $hash -Thumb $thumb -Name $($meta.Name) -UserSid $($me.User.Value) -ClientPid $PID"
    $admin = Start-Process -FilePath "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe" -ArgumentList $arguments -Verb RunAs -WindowStyle Hidden -PassThru
    $end = (Get-Date).AddSeconds(65)
    do {
        Start-Sleep -Milliseconds 900
        $app = Get-AppxPackage -Name $meta.Name
        if ($admin.HasExited) {throw "Elevated installation failed ($($admin.ExitCode)). Check AppXDeploymentServer."}
    } until ($app -or (Get-Date) -ge $end)
    if (!$app -or $app.Status -ne 'Ok') {throw 'Test package did not register'}
    $app | Select-Object Name,Version,SignatureKind,Status | Format-List
    $exe = Join-Path $app.InstallLocation 'PulseMetrics.exe'
    $service = Get-Service -Name PulseRustStoreSensors
    $service | Select-Object Name,Status,StartType | Format-List
    if ($running) {
        $running | Stop-Process
        $restart = $true
        Start-Sleep -Seconds 3
    }
    Start-Process -FilePath "$env:SystemRoot\explorer.exe" -ArgumentList "shell:AppsFolder\$($app.PackageFamilyName)!PulseMetrics" -WindowStyle Hidden
    Start-Sleep -Seconds 7
    $gui=Get-Process -Name PulseMetrics -ErrorAction SilentlyContinue | Where-Object Path -eq $exe
    $service.Refresh()
    "App processes: $(@($gui).Count). Service after app launch: $($service.Status)"
    $started = $gui -and $service.Status -eq 'Running'
    if ($gui) {
        $gui | Stop-Process
        Start-Sleep -Seconds 4
    }
    $service.Refresh()
    "Service after exit: $($service.Status)"
    if (!$started -or $service.Status -ne 'Stopped') {throw 'Service lifecycle check failed'}
    $failures = @()
    foreach ($case in 'live_temperature','live_rates') {
        cargo test --features store --locked --offline $case -- --ignored --nocapture
        "$case exit: $LASTEXITCODE"
        if ($LASTEXITCODE) { $failures += $case }
        Start-Sleep -Seconds 3
    }
    if ($failures) {throw "Failed tests: $failures"}
} finally {
    New-Item -Type File -Path "$dir\finished" -Force | Out-Null
    if ($admin -and !$admin.WaitForExit(60000)) {Write-Warning 'Cleanup still running'}
    if ($restart) {Start-Process -FilePath $portable -WorkingDirectory (Split-Path -Parent $portable) -WindowStyle Hidden}
    if ((Get-FileHash -LiteralPath $Package).Hash -ne $original) {throw 'Original package changed'}
    if ((Get-AppxPackage -Name $meta.Name) -or (Get-Service PulseRustStoreSensors -ErrorAction SilentlyContinue) -or (Test-Path "Cert:\LocalMachine\TrustedPeople\$thumb") -or (Test-Path "Cert:\CurrentUser\My\$thumb")) {throw 'Cleanup incomplete'}
    if ((Get-FileHash -LiteralPath $copy).Hash -eq $hash) {Remove-Item -LiteralPath $copy}
    'Verified cleanup: no test package, service or certificate. Original package unchanged.'
}
