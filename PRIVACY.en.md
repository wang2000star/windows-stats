# Pulse Metrics Privacy Policy

**English** · [简体中文](PRIVACY.md)

Updated December 15, 2026. Applies to Pulse Metrics 0.15.3.0 and 0.15.4.0 (Microsoft Store) and Pulse Rust 0.15.3 and 0.15.4 (portable).

Pulse Metrics displays system information on your computer. You do not need an account. The app does not send device readings, process information, network addresses or wallpaper to the developer, advertisers or analytics providers. It includes no advertising, analytics or crash reporting.

## Editions

The Microsoft Store app runs without a sensor service. It shows network totals and per-process TCP connection counts. It does not collect CPU package temperature, per-process network transfer rates or Windows network events.

The portable app offers those additional measurements through **Enhanced monitoring**. This choice is unchecked by default and saved locally. Turning it off disconnects the service without uninstalling it. Right-click the bar to change the setting.

## What Pulse reads

- **Devices and performance.** Windows interfaces and local sensors provide processor, memory, graphics, storage, battery, temperature, uptime and performance counter data. Availability depends on hardware, drivers and enabled features.
- **Processes.** Detail panels may display process names and identifiers, CPU and memory usage, GPU engines, I/O, connection counts and network speeds. Names may reveal which applications you use.
- **Network.** Pulse reads adapter names, status, link speeds, bytes sent and received, local IPv4 addresses and MAC addresses. Addresses are masked by default. Pulse examines network addresses in memory when reading connection tables and network events to exclude loopback traffic. It does not inspect payloads, store lists of remote endpoints or record browsing history.
- **Desktop appearance.** If wallpaper tint is enabled, Pulse samples a small set of colors from the local wallpaper file in memory. It does not capture application windows or save a copy of the wallpaper.

## Service and network communication

If you enable enhanced monitoring in the portable app, a Windows service runs on demand as LocalSystem to read CPU package temperature and aggregate per-process traffic. The desktop app runs as a standard user. Readings travel over local, one-way named pipes. The app checks the service process. The service only provides traffic data to the same process connected to the temperature pipe.

This portable service subscribes to Windows network events only while classic network details are open. Events can cover multiple sessions. The service totals bytes by process and filters results to the current sign-in session before sending them to the interface. Reports contain process IDs, byte counts, sample times and completeness flags. They contain no network addresses. When the panel closes or you switch metrics, the service ends the subscription once it detects the disconnect.

Only **Test router** sends up to ten ICMP echo requests to the local default IPv4 gateway. The gateway sees the requests and the source address. The test does not contact an external speed-test server. Windows supplies the normal connectivity status.

## Storage, access and deletion

- Monitoring history, process details and sampled colors stay in memory. Pulse retains 60 regular samples and up to 15 minutes of data for CPU averages. Exiting releases memory. The optional portable service stops after the client disconnects.
- Pulse saves preferences such as language, visible metrics, order, position and colors under the current Windows user's local application data folder in `PulseRust\settings.json` (portable) or `PulseMetrics\settings.json` (Store). Windows may redirect Store settings to an app-specific directory. This file contains no history, process lists, network addresses or wallpaper. Administrators and programs with access to that folder may read these preferences.
- You can inspect readings, change visible metrics, turn off wallpaper tint or reset the layout. Hiding the temperature column changes only the display. To stop all monitoring, right-click the bar and exit. To delete preferences, use Reset under Windows Settings → Apps → Installed apps if available, or exit and delete the settings file.
- Check process and adapter names before sharing screenshots. **Show IP/MAC** reveals addresses until you close the network panel or change metrics.

## Contact and changes

For help viewing, correcting or removing local data, contact the developer through [project support](https://github.com/wang2000star/windows-stats/issues). Do not include addresses, personal files or unredacted screenshots in public issues. The developer holds no monitoring records to retrieve remotely.

Microsoft Store and GitHub apply their own privacy policies to activity on their platforms. This page and its date will be updated if the app's data practices change.
