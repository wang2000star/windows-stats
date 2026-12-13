[CmdletBinding()]
param([switch]$Uninstall,[switch]$VerifySensor)
$ErrorActionPreference = 'Stop'
$msi = Join-Path $PSScriptRoot 'Pulse.Thermal.msi'
if (!(Test-Path -LiteralPath $msi)) {
    $msi = Join-Path (Split-Path -Parent $PSScriptRoot) '发布\Pulse-Rust\Pulse.Thermal.msi'
}
if (!(Test-Path -LiteralPath $msi -PathType Leaf)) {throw 'Pulse.Thermal.msi is missing. Use the full ZIP. / 缺少 Pulse.Thermal.msi。请使用完整发布包。'}
$action = if ($Uninstall) {'/x'} else {'/i'}
$log = Join-Path $env:TEMP ('PulseThermal-' + [guid]::NewGuid().ToString('N') + '.log')
$argList = "$action ""$msi"" /qn /norestart /L*v ""$log"""
if ($VerifySensor -and !$Uninstall) { $argList += ' VERIFYCPU=1' }
$run = @{
    FilePath = "$env:SystemRoot\System32\msiexec.exe"
    ArgumentList = $argList
    WindowStyle = 'Hidden'
    Wait = $true
    PassThru = $true
}
if (![Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    $run.Verb = 'RunAs'
}
$proc = Start-Process @run
if ($proc.ExitCode -notin 0,3010) {throw "Windows Installer exit code / 返回码 $($proc.ExitCode). Log / 日志: $log"}
if ($proc.ExitCode -eq 3010) { Write-Warning 'Restart Windows to finish. / Windows 提示需要重启才能完成变更。' }
if ($Uninstall) { 'Pulse sensor service removed. / 已卸载 Pulse 温度采集服务。' }
else { Get-Service -Name PulseRustThermal | Select-Object Name,Status,StartType }
