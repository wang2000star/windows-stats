# Shared by the desktop ZIP and the standalone Microsoft Store package.
param([Parameter(Mandatory)]$Meta,[Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'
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
return ,$notices
