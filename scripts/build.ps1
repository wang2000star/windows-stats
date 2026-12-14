param([switch] $WithThermal, [string] $Destination = '发布\Pulse-Rust',[string]$ServiceOutput)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        $env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
    }
    function Invoke-PulseCargo {
        & cargo @args
        if ($LASTEXITCODE -ne 0) { throw "cargo $args failed ($LASTEXITCODE)" }
    }
    Invoke-PulseCargo fmt --check
    Invoke-PulseCargo clippy --all-targets --locked '--' -D warnings
    Invoke-PulseCargo test --locked
    Invoke-PulseCargo build --release --locked
    & .\scripts\check-runtime.ps1 -Path 'target\release\pulse-rs.exe'
    $dest = [IO.Path]::GetFullPath($Destination, (Get-Location).Path)
    New-Item -ItemType Directory -Force -Path $dest | Out-Null
    if ($WithThermal) {
        & .\scripts\build-thermal.ps1 -Destination $dest -ServiceOutput $ServiceOutput
        Copy-Item -LiteralPath 'scripts\Temperature.ps1' -Destination $dest -Force
    }
    Copy-Item -LiteralPath 'target\release\pulse-rs.exe' -Destination "$dest\Pulse-Rust.exe" -Force
    Copy-Item -LiteralPath LICENSE -Destination "$dest\LICENSE.txt" -Force
    Get-FileHash -LiteralPath "$dest\Pulse-Rust.exe" -Algorithm SHA256
} finally {
    Pop-Location
}
