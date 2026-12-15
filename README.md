# Pulse Metrics

**English** · [简体中文](README.zh-CN.md)

**Free for noncommercial use.** Starting with 0.15.1, commercial use, including internal business use, requires prior written permission or a valid paid commercial license. Public redistribution requires express authorization. [License](LICENSE) · [Licensing inquiries](https://github.com/wang2000star/windows-stats/issues) (public, no confidential details).

A lightweight taskbar monitor for **Windows 11 x64**, built with Rust and Win32. See CPU load, memory use, GPU activity and network speeds at a glance. Click a metric to find the process behind a spike.

[Website & download](https://wfz521.com/pulse/) · [GitHub Releases](https://github.com/wang2000star/windows-stats/releases/latest) · [Quick start](#quick-start) · [Privacy](PRIVACY.en.md) · [Report an issue](https://github.com/wang2000star/windows-stats/issues)

**Language** · Starting with 0.15.0, Pulse opens in English. Right-click the bar and choose **Language / 语言 → 简体中文** to switch to Simplified Chinese. Choose **English** to switch back. Changes take effect immediately and survive restarts and layout resets.

<p>
  <img src="docs/images/en-US/01-CPU.png" width="49%" alt="CPU panel with package temperature, per-core load and top processes">
  <img src="docs/images/en-US/03-Memory.png" width="49%" alt="Light memory panel showing system commit and private working sets">
</p>

Rendered by Pulse with sample data. See the [Network](docs/images/en-US/02-Network.png) and [GPU](docs/images/en-US/04-GPU.png) panels too.

## Quick start

1. Download the `win-x64.zip` archive and its `.sha256` file from [GitHub Releases](https://github.com/wang2000star/windows-stats/releases/latest). For the bilingual interface, choose 0.15.0 or newer or [build from source](#build-from-source).
2. Run `Get-FileHash .\Pulse-Rust-*-win-x64.zip -Algorithm SHA256` in PowerShell and compare the matching hash. The portable executable and installer are unsigned.
3. Extract the entire ZIP to a permanent folder. Open **Pulse-Rust.exe** as a standard user. The portable build is called Pulse Rust. Pulse Metrics is the Microsoft Store edition.
4. Starting with 0.15.3, first launch offers an unchecked box for CPU temperature and per-process network speeds. Leave it unchecked for basic monitoring. If selected, Pulse opens the bundled `Pulse.Thermal.msi` only when the service is missing. Installation needs administrator approval. Right-click **Enhanced monitoring** to change this choice. See [service setup and removal](docs/Sensors.md).

**Upgrading enhanced monitoring to 0.15.4** · Exit Pulse and run the bundled `Pulse.Thermal.msi` to stop the service from retaining unused CPU sensor history. Replacing the EXE alone does not update an installed service.

**Microsoft Store edition** · Pulse Metrics 0.15.3.0 and later run without a service. It shows total network speeds and per-process TCP connection counts. CPU package temperature and per-process transfer rates are exclusive to enhanced monitoring in the portable edition.

Exit Pulse before replacing files. Per-process network rates require both client and service version 0.14.0 or later. Older services can still provide temperature readings.

## Using Pulse

| To… | Action |
| --- | --- |
| Inspect a metric | Click its taskbar value. Click again or press Esc to close. The upper and lower items in a shared column are separate targets. |
| Keep details visible | Click the pin. Use ← and → to switch panels, or hover over another metric for about 165 ms. Disable this under **Taskbar style**. |
| Inspect a spike | Hover over a graph. The selected history stays still while live sampling continues. Move off the graph to see current process and disk details. |
| See more rows | Scroll, or use ↑, ↓, Page Up, Page Down, Home and End. |
| Move the bar | Ctrl + drag on the primary display. Right-click **Position** for the left edge, empty space, Start button or floating placement. |
| Customize | Right-click **Metrics** to add Graphics or another reading. Right-click a metric to move it. **Appearance** controls theme, borders, dividers and wallpaper tint. |
| Change the layout | **Taskbar style** offers Classic menu bar, Two rows, Single row, Minimal, Compact and Trends. **Reset layout** returns to Two rows. |

A new installation starts in Classic mode. The bar shows CPU, RAM, system drive usage, network and a battery if present. Red means upload and blue means download. Click the CPU temperature to switch between load and temperature history. Hiding the separate temperature column leaves sampling on.

Classic and other styles remember separate metric orders, borders, column dividers and automatic temperature columns. Two rows can show a 16-sample trend under a standalone CPU, memory, GPU or temperature value. Arrows show transfer direction. R and W denote disk reads and writes. Short rates use powers of 1024.

Pulse uses a topmost window and estimates space on the primary display with a centered Windows 11 taskbar. It narrows or floats at the top if needed. Multi-monitor setups, mixed DPI, auto-hide and left-aligned taskbars have limited testing.

## Reading the panels

Main readings update once a second. Charts retain 60 samples in memory. Some details take two samples to appear. A dash indicates an unavailable reading.

| Panel | What the numbers mean |
| --- | --- |
| CPU | System and user time, package temperature, frequency reported by Windows, uptime and up to 32 logical CPU bars. The 1, 5 and 15 minute averages are time-weighted CPU usage. Core groups depend on the topology exposed by Windows. |
| Memory | Physical RAM usage, nonpaged pool, system cache, page file and committed memory. Commit usage is committed bytes divided by the commit limit. These values overlap. The low-memory indicator comes from Windows. |
| GPU | The busiest individual engine across adapters, dedicated and shared memory, and top processes grouped by name. Engine loads are not summed across adapters. GPU counters depend on the driver. |
| Disk | The classic bar shows system volume usage. Graphs show reads and writes across physical disks. Compatible NVMe devices may expose temperature, warnings, wear and lifetime transfers. Process I/O can also include network and device traffic. |
| Network | Physical Wi-Fi and Ethernet rates, session totals and adapter history. The classic panel ranks up to five process groups by combined TCP and UDP traffic in your session. It excludes loopback and falls back to TCP counts if rates are unavailable. VPNs and other sessions can make totals differ. |
| Battery | Charge, power source, estimated time, capacity, cycles, voltage, current and temperature when available. Charging limits and changes in power affect estimates. |

Opening a detail panel enables additional work. CPU and memory system details refresh every ten seconds when closed and every second when open. GPU process rankings and memory queries stop when the panel closes. Disk health is cached for 30 seconds and battery details for three. The CPU average uses up to 15 minutes of in-memory data.

**Test router** sends up to ten ICMP requests to the active private IPv4 gateway, one per second. Stop it by closing the panel, switching metrics or choosing Stop. Latency and jitter describe the local hop only. **Show IP/MAC** reveals masked addresses until the panel closes or you switch metrics. Check process and adapter names before sharing a screenshot.

## Privacy and startup

No account, ads or analytics. Readings and rankings stay in memory. Wallpaper tint samples colors from the local wallpaper file. Preferences live in `%LOCALAPPDATA%\PulseRust\settings.json`. Launch at sign-in is off by default in the portable build. The sensor service runs on demand and stops after the client disconnects. See the [privacy policy](PRIVACY.en.md).

## Build from source

Install Rust stable for `x86_64-pc-windows-msvc`, the MSVC linker, Windows SDK and PowerShell 7. Close any running copy before replacing it.

~~~powershell
cargo test --locked
cargo run --locked -- --probe
cargo run --locked
~~~

For distributable builds, run the following from the repository root. The standard build checks formatting, Clippy and unit tests before compiling in release mode.

~~~powershell
.\scripts\build.ps1 -Destination target/dist
& ".\target\dist\Pulse-Rust.exe"
~~~

The full build also needs .NET SDK 9 with Native AOT prerequisites and WiX 5.0.2, which the script installs locally if missing.

~~~powershell
.\scripts\build.ps1 -WithThermal -Destination target/dist
.\scripts\package.ps1 -Destination target/dist -Output target/out
~~~

The ZIP includes the desktop app, service MSI, PowerShell helper, bilingual quick start, LICENSE.txt and third-party notices. Right-click the bar and select **About & licensing** for the version and licensing details. A SHA-256 file is written alongside the ZIP. See [Microsoft Store packaging](docs/Store.build.en.md) and the [English listing](docs/Store.en-US.md).

## Contributing

- `src/ui.rs` manages the Win32 windows, menus and sampling thread. Keep hardware enumeration off the UI thread.
- `src/model.rs` defines settings, layout and history. `src/i18n.rs` handles language selection. Use `tr` and `tr_format!` with English first, then Simplified Chinese. Keep display labels separate from privacy checks.
- `src/paint` and `src/chart.rs` draw the panels. Run `cargo test --locked render_store_previews -- --ignored` to regenerate synthetic previews for both languages.
- `src/sensors.rs`, `src/details` and `src/hardware.rs` read counters and device information. `sensor-bridge` contains the on-demand Native AOT service.
- Run `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and tests both with and without `--features store`. GitHub Actions builds Windows x64 on main and publishes only on matching version tags.
