param([string]$Destination = '发布\Pulse-Rust',[string]$ServiceOutput)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $version = (Select-String -Path 'Cargo.toml' -Pattern '^version = "([0-9.]+)"').Matches[0].Groups[1].Value
    $project = 'sensor-bridge\Pulse.Thermal.csproj'
    $stage = Join-Path (Get-Location) ('target\service-' + [guid]::NewGuid().ToString('N'))
    $payload = Join-Path $stage 'payload'
    $wix = '.\target\wixtools\wix.exe'
    if (!(Test-Path -LiteralPath $wix)) {
        dotnet tool install wix --version 5.0.2 --tool-path .\target\wixtools
        if ($LASTEXITCODE) {throw 'WiX installation failed'}
    }
    dotnet restore $project -r win-x64 --locked-mode
    if ($LASTEXITCODE) { throw 'Temperature service restore failed' }
    # The original .NET apphost shipped with FileVersion 1.0.0.0. Keep the
    # native file version increasing across that transition and subsequent releases.
    dotnet publish $project -c Release -r win-x64 --self-contained true --no-restore -p:Version=$version -p:FileVersion=1.$version -o $payload
    if ($LASTEXITCODE) { throw 'Temperature service build failed' }
    dotnet run --project tests/SensorHistory -c Release
    if ($LASTEXITCODE) { throw 'Sensor history regression test failed' }
    & .\scripts\check-runtime.ps1 -Path "$payload\Pulse.Thermal.exe"
    $test = Start-Process -FilePath "$payload\Pulse.Thermal.exe" -ArgumentList '--test-network' -WindowStyle Hidden -PassThru -Wait
    if ($test.ExitCode -ne 0) { throw "Network self-test failed ($($test.ExitCode))" }
    New-Item -Path $Destination -ItemType Directory -Force | Out-Null
    $msi = Join-Path $Destination 'Pulse.Thermal.msi'
    & $wix build sensor-bridge\Service.wxs -arch x64 -d "Version=$version" -d "Payload=$payload" -intermediatefolder $stage -pdbtype none -o $msi
    if ($LASTEXITCODE) { throw 'MSI build failed' }
    if ($ServiceOutput) { Copy-Item -LiteralPath "$payload\Pulse.Thermal.exe" -Destination $ServiceOutput }
    Get-FileHash -LiteralPath $msi
} finally { Pop-Location }
