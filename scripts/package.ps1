# Run after build.ps1 -WithThermal, with the same -Destination.
[CmdletBinding()]
param([string]$Destination = '发布\Pulse-Rust', [string]$Output = '发布')
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $meta = cargo metadata --format-version 1 --offline --locked | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Cargo metadata unavailable' }
    $version = ($meta.packages | Where-Object name -eq 'pulse-rs').version
    $base = "Pulse-Rust-$version-win-x64"
    $stage = Join-Path $PWD "target\package-$([guid]::NewGuid().ToString('N'))"
    New-Item -Type Directory -Path $stage | Out-Null
    $outputDir = New-Item -Type Directory -Force -Path $Output
    $zip = Join-Path $outputDir.FullName "$base.zip"
    foreach ($name in 'Pulse-Rust.exe','Pulse.Thermal.msi','Temperature.ps1') {
        Copy-Item -LiteralPath (Join-Path $Destination $name) -Destination $stage
    }
    if ((Get-FileHash "$stage\Pulse-Rust.exe").Hash -ne (Get-FileHash 'target\release\pulse-rs.exe').Hash) {
        throw 'Build and package executables do not match'
    }
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $database = $installer.OpenDatabase("$stage\Pulse.Thermal.msi", 0)
    $view = $database.OpenView("SELECT Value FROM Property WHERE Property='ProductVersion'")
    $view.Execute()
    if ($view.Fetch().StringData(1) -ne $version) { throw 'Unexpected MSI product version' }
    $view.Close()
    Copy-Item -LiteralPath 'docs\QuickStart.txt' -Destination $stage
    Copy-Item -LiteralPath LICENSE -Destination "$stage\LICENSE.txt"

    # Only use dependency metadata and licenses, never the developer's own paths or settings.
    $notices = [Collections.Generic.List[string]]::new()
    $notices.Add("Pulse Rust $version — https://github.com/wang2000star/windows-stats")
    $notices.Add("Third-party components retain their respective licenses.")
    $notices.Add("Rust standard library — https://github.com/rust-lang/rust — MIT OR Apache-2.0")
    foreach ($pkg in $meta.packages | Where-Object source) {
        $notices.Add("$($pkg.name) $($pkg.version) — $($pkg.license)")
        $folder = Split-Path -Parent $pkg.manifest_path
        $notices.Add((Get-Content -Raw -LiteralPath "$folder\LICENSE-MIT"))
        if ($pkg.name -eq 'unicode-ident') {
            $notices.Add((Get-Content -Raw -LiteralPath "$folder\LICENSE-UNICODE"))
        }
    }
    $packages = (Get-Content -Raw 'sensor-bridge\packages.lock.json' | ConvertFrom-Json -AsHashtable).dependencies['net8.0-windows7.0']
    $cache = (Get-Content -Raw 'sensor-bridge\obj\project.assets.json' | ConvertFrom-Json -AsHashtable).project.restore.packagesPath
    $notices.Add("MPL-2.0 components are unmodified. Corresponding source trees are linked below. License at https://mozilla.org/MPL/2.0/")
    foreach ($name in $packages.Keys) {
        if ($name -match '^(runtime\.|Microsoft\.)') { continue }
        $v = $packages[$name].resolved
        $folder = Join-Path $cache "$name\$v"
        $p = ([xml](Get-Content -Raw -LiteralPath "$folder\$name.nuspec")).package.metadata
        $notices.Add("$name $v — $($p.copyright) — https://www.nuget.org/packages/$name/$v")
        if ($p.license.InnerText -eq 'MPL-2.0') {
            $notices.Add("MPL-2.0 source: $($p.repository.url)/tree/$($p.repository.commit)")
        } elseif ($name -eq 'HidSharp') {
            $notices.Add((Get-Content -Raw -LiteralPath "$folder\LICENSE.txt"))
        } else {
            $notices.Add("License: $($p.licenseUrl)")
        }
    }
    $runtime = Join-Path $cache "microsoft.netcore.app.runtime.win-x64\$($packages['Microsoft.DotNet.ILCompiler'].resolved)"
    $notices.Add((Get-Content -Raw -LiteralPath "$runtime\LICENSE.TXT"))
    $notices.Add((Get-Content -Raw -LiteralPath "$runtime\THIRD-PARTY-NOTICES.TXT"))
    $notices | Set-Content -Encoding utf8 "$stage\THIRD-PARTY-NOTICES.txt"

    $files = Get-ChildItem -LiteralPath $stage -File
    Compress-Archive -LiteralPath $files.FullName -DestinationPath $zip -Force
    $archive = [IO.Compression.ZipFile]::OpenRead($zip)
    try {
        if ($archive.Entries.Count -ne 6) { throw 'Unexpected ZIP contents' }
        foreach ($file in $files) {
            $stream = $archive.GetEntry($file.Name).Open()
            try {
                if ((Get-FileHash -InputStream $stream).Hash -ne (Get-FileHash $file.FullName).Hash) {
                    throw "Archive verification failed for $($file.Name)"
                }
            } finally { $stream.Dispose() }
        }
    } finally { $archive.Dispose() }
    $hash = (Get-FileHash $zip).Hash.ToLowerInvariant()
    "$hash  $base.zip" | Set-Content -Encoding ascii "$zip.sha256"
    "Verified $zip ($hash)"
} finally {
    Pop-Location
}
