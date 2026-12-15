#Requires -Version 7
[CmdletBinding()]
param(
    [string]$Identity = 'target\store-identity.json',
    [string]$Output = '发布\Store'
)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
    $id = Get-Content -LiteralPath $Identity -Raw | ConvertFrom-Json
    foreach ($field in 'Name','Publisher','PublisherDisplayName') {
        if ([string]::IsNullOrWhiteSpace($id.$field)) {throw "Missing $field in $Identity"}
    }
    $version = (Select-String -Path 'Cargo.toml' -Pattern '^version = "([0-9.]+)"').Matches[0].Groups[1].Value
    $make = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" |
        Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
    if (!$make) { throw 'Install the Windows SDK first.' }
    $stage = New-Item -Type Directory -Path "target\store-$([guid]::NewGuid().ToString('N'))"
    $root = New-Item -Type Directory -Path "$stage\app"
    $outDir = New-Item -Type Directory -Force -Path $Output
    $msix = Join-Path $outDir "PulseMetrics-$version.0-x64.msix"
    cargo clippy --locked --features store --all-targets -- -D warnings
    if ($LASTEXITCODE) { throw 'Store lint failed' }
    cargo test --locked --features store
    if ($LASTEXITCODE) { throw 'Store tests failed' }
    cargo build --release --locked --features store --target-dir target/store-build
    if ($LASTEXITCODE) { throw 'Store build failed' }
    Copy-Item -LiteralPath 'target\store-build\release\pulse-rs.exe' -Destination "$root\PulseMetrics.exe"
    $meta = cargo metadata --format-version 1 --offline --locked | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Cargo metadata unavailable' }
    $notices = & .\scripts\rust-notices.ps1 -Meta $meta -Version $version
    $notices | Set-Content -Encoding utf8 "$root\THIRD-PARTY-NOTICES.txt"
    Copy-Item -LiteralPath LICENSE -Destination "$root\LICENSE.txt"

    Add-Type -AssemblyName System.Drawing
    $assets = New-Item -Type Directory -Path "$root\Assets"
    foreach ($size in 44,50,150) {
        $bitmap = [Drawing.Bitmap]::new($size,$size)
        $g = [Drawing.Graphics]::FromImage($bitmap)
        $path = [Drawing.Drawing2D.GraphicsPath]::new()
        $pen = [Drawing.Pen]::new([Drawing.Color]::White,7)
        $brush = [Drawing.Drawing2D.LinearGradientBrush]::new([Drawing.Rectangle]::new(0,0,100,100),
            [Drawing.Color]::FromArgb(33,164,248),[Drawing.Color]::FromArgb(30,44,124),65.0)
        try {
            $g.SmoothingMode = 'AntiAlias'
            $g.ScaleTransform(($size/100),($size/100))
            $path.AddArc(2,2,44,44,180,90)
            $path.AddArc(54,2,44,44,270,90)
            $path.AddArc(54,54,44,44,0,90)
            $path.AddArc(2,54,44,44,90,90)
            $path.CloseFigure()
            $g.FillPath($brush,$path)
            $pen.LineJoin = 'Round'
            $pen.StartCap = $pen.EndCap = 'Round'
            $g.DrawLines($pen,[Drawing.Point[]]@('16,54','31,54','42,25','56,75','67,47','84,47'))
            $bitmap.Save("$assets\Logo$size.png",[Drawing.Imaging.ImageFormat]::Png)
        } finally { $brush.Dispose(); $pen.Dispose(); $path.Dispose(); $g.Dispose(); $bitmap.Dispose() }
    }
    [xml]$manifest = @"
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
 xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
 xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
 IgnorableNamespaces="uap rescap">
 <Identity Name="placeholder" Publisher="placeholder" Version="$version.0" ProcessorArchitecture="x64"/>
 <Properties>
  <DisplayName>Pulse Metrics</DisplayName>
  <PublisherDisplayName>placeholder</PublisherDisplayName>
  <Logo>Assets\Logo50.png</Logo>
 </Properties>
 <Dependencies><TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.22000.0" MaxVersionTested="10.0.26100.0"/></Dependencies>
 <Resources><Resource Language="en-US"/><Resource Language="zh-CN"/></Resources>
 <Applications>
  <Application Id="PulseMetrics" Executable="PulseMetrics.exe" EntryPoint="Windows.FullTrustApplication">
   <uap:VisualElements DisplayName="Pulse Metrics" Description="Pulse Metrics" BackgroundColor="transparent"
     Square150x150Logo="Assets\Logo150.png" Square44x44Logo="Assets\Logo44.png">
   </uap:VisualElements>
  </Application>
 </Applications>
 <Capabilities>
  <rescap:Capability Name="runFullTrust"/>
 </Capabilities>
</Package>
"@
    $manifest.Package.Identity.Name = $id.Name
    $manifest.Package.Identity.Publisher = $id.Publisher
    $manifest.Package.Properties.PublisherDisplayName = $id.PublisherDisplayName
    $manifest.Save("$root\AppxManifest.xml")
    & .\scripts\check-runtime.ps1 -Store -Path (Get-ChildItem -LiteralPath $root -Filter '*.exe').FullName
    & $make.FullName pack /d $root.FullName /p $msix /o
    if ($LASTEXITCODE) { throw 'MakeAppx pack failed' }
    & $make.FullName unpack /p $msix /d "$stage\verify" /o
    if ($LASTEXITCODE) { throw 'MakeAppx unpack failed' }
    [xml]$actual = Get-Content -LiteralPath "$stage\verify\AppxManifest.xml" -Raw
    if ($actual.Package.Capabilities.Capability.Name -join ',' -ne 'runFullTrust' -or
        $actual.OuterXml -match 'windows\.service|Pulse.Thermal|localSystemServices|packagedServices' -or
        (Get-ChildItem "$stage\verify" -Recurse -Include '*.exe','*.msi','*.dll','*.ps1').Name -join ',' -ne 'PulseMetrics.exe') {
        throw 'Unexpected service, capability or binary in basic MSIX'
    }
    foreach ($file in Get-ChildItem -LiteralPath $root.FullName -File -Recurse) {
        $relative = [IO.Path]::GetRelativePath($root.FullName,$file.FullName)
        if ((Get-FileHash $file.FullName).Hash -ne (Get-FileHash "$stage\verify\$relative").Hash) {throw "Mismatch: $relative"}
    }
    Get-FileHash -LiteralPath $msix
} finally { Pop-Location }
