# Sensor service and startup

**English** · [简体中文](温度助手和登录启动.md) · [Readme](../README.md)

These instructions apply to the portable edition. The Store build from 0.15.3.0 onward has no sensor service or service controls.

## Install or upgrade

1. Extract the entire ZIP. Open **Pulse-Rust.exe** as a standard user.
2. On first launch, select the unchecked box for CPU temperature and per-process speeds. Use **Enhanced monitoring** on the right-click menu to change your choice later. If the service is missing, the app opens **Pulse.Thermal.msi**. Confirm the Windows administrator prompt to install it. Turning enhanced monitoring off disconnects the client without uninstalling the service.
3. Open CPU details to check the package temperature. Click it to switch between load and temperature history. **Metrics → CPU temperature (separate column)** only affects the taskbar.
4. To update, exit Pulse first and run the new MSI. Older services can report temperature. Process rates require version 0.14.0 or later. On a device already reporting package temperature, `.\Temperature.ps1 -VerifySensor` tests a reading during installation and rolls back on failure.

The desktop app and installer are unsigned. The service uses LibreHardwareMonitor and only enables the CPU channel. Some hardware requires a compatible driver such as PawnIO. Pulse does not install drivers. Readings expire after 3.5 seconds.

## When the service runs

**Start Pulse at sign-in** only controls the current user's startup entry. It is off by default. Pulse starts the manual service `PulseRustThermal` on demand. The service runs as LocalSystem, accepts one local client and stops after it disconnects. A stopped service is normal while Pulse is closed. Check with `sc.exe query PulseRustThermal`.

The client reads one-way pipes. When classic Network is open, the service verifies that the network and temperature pipes share the same client. Windows ETW events are processed in memory. The service excludes loopback and reports up to 64 processes in the current session with their byte deltas each second. Pulse groups matching names and displays up to five. Other sessions, VPNs, short-lived processes and virtual adapters can explain differences from physical adapter rates. Missing events or truncated reports are flagged as partial. Closing Network stops the subscription. See [privacy](../PRIVACY.en.md).

## Remove

Turn off launch at sign-in and exit Pulse. Remove **Pulse CPU Sensors / CPU 温度采集** (formerly **Pulse CPU 温度采集**) in Windows Installed apps, or run `.\Temperature.ps1 -Uninstall` from the matching release. Removing the service leaves the portable client and preferences intact. Delete the extracted directory to remove the client.
