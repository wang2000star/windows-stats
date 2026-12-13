# Sensor service and startup

**English** · [简体中文](温度助手和登录启动.md) · [Readme](../README.md)

These instructions cover the portable version. The Store package includes its own on-demand service. It does not use the portable MSI or startup menu.

## Install or upgrade

1. Extract the entire ZIP. Open **Pulse-Rust.exe** as a standard user.
2. In CPU details, click **Install sensors**. Alternatively, open **Pulse.Thermal.msi** in the extracted folder or run `.\Temperature.ps1` in PowerShell. Confirm the Windows administrator prompt to install the service under `Program Files\Pulse Rust\Thermal`. No separate .NET runtime is required.
3. Open CPU details to check the package temperature. Click it to switch between load and temperature history. **Metrics → CPU temperature (separate column)** only affects the taskbar.
4. To update, exit Pulse first and run the new MSI. Older services can report temperature. Process rates require version 0.14.0 or later. On a device already reporting package temperature, `.\Temperature.ps1 -VerifySensor` tests a reading during installation and rolls back on failure.

The desktop app and installer are unsigned. The service uses LibreHardwareMonitor and only enables the CPU channel. Some hardware requires a compatible driver such as PawnIO. Pulse does not install drivers. Readings expire after 3.5 seconds.

## When the service runs

**Start Pulse at sign-in** only controls the current user's startup entry. It is off by default. Pulse starts the manual service `PulseRustThermal` on demand. The service runs as LocalSystem, accepts one local client and stops after it disconnects. A stopped service is normal while Pulse is closed. Check with `sc.exe query PulseRustThermal`.

The client reads one-way pipes. When classic Network is open, the service verifies that the network and temperature pipes share the same client. Windows ETW events are processed in memory. The service excludes loopback and reports up to 64 processes in the current session with their byte deltas each second. Pulse groups matching names and displays up to five. Other sessions, VPNs, short-lived processes and virtual adapters can explain differences from physical adapter rates. Missing events or truncated reports are flagged as partial. Closing Network stops the subscription. See [privacy](../PRIVACY.en.md).

## Remove

Turn off launch at sign-in and exit Pulse. Remove **Pulse CPU Sensors / CPU 温度采集** (formerly **Pulse CPU 温度采集**) in Windows Installed apps, or run `.\Temperature.ps1 -Uninstall` from the matching release. Removing the service leaves the portable client and preferences intact. Delete the extracted directory to remove the client.
