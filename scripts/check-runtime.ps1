# Inspect the binaries we ship, even if RUSTFLAGS overrode .cargo/config.toml.
param([Parameter(Mandatory)][string[]]$Path, [switch]$Store)
$ErrorActionPreference = 'Stop'
$dumpbin = (Get-Command dumpbin.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1).Source
if (!$dumpbin) {
    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    $dumpbin = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -find 'VC\Tools\MSVC\*\bin\Hostx64\x64\dumpbin.exe' |
        Sort-Object { [version]($_.Split('\')[-5]) } -Descending | Select-Object -First 1
}
if (!$dumpbin) { throw 'Install Visual Studio x64 build tools to inspect Windows imports.' }
foreach ($file in $Path) {
    $imports = & $dumpbin /nologo /dependents (Get-Item -LiteralPath $file).FullName
    if ($LASTEXITCODE -or !($imports -match '^\s*kernel32\.dll\s*$')) {
        throw "Could not verify DLL imports for $file"
    }
    # Windows 11 supplies the Universal CRT (api-ms-win-crt-*).
    $external = $imports -match '^\s*(vcruntime|msvcp|msvcr|concrt|vcomp)\d.*\.dll\s*$'
    if ($external) { throw "$file requires an external Visual C++ runtime: $($external -join ', ')" }
    if ($Store) {
        $symbols = & $dumpbin /nologo /imports (Get-Item -LiteralPath $file).FullName
        $services = $symbols -match '\b((OpenSCManager|OpenService|CreateService|StartService)[AW]|GetNamedPipeServerProcessId|QueryServiceStatusEx)\b'
        if ($LASTEXITCODE -or !$symbols -or $services) {
            throw "Unexpected service imports or failed inspection of $file $($services -join ', ')"
        }
        Write-Host "Verified absence of sensor service imports: $file"
    }
    Write-Host "Verified VC++ runtime independence: $file"
}
