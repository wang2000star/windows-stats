# Building Pulse Metrics for Microsoft Store

**English** · [简体中文](Store.md) · [Readme](../README.md)

We withdrew 0.15.0.0. Starting with 0.15.1.0, the package includes LICENSE.txt. Set the additional license terms in each Store listing to the corresponding language's license URL and retain third-party notices. Follow the [release checks and website cleanup steps](../download-site/README.md) for each release.

## Packaging

Use PowerShell 7, Rust stable for x86_64-pc-windows-msvc with Clippy, Visual Studio build tools and MakeAppx from the Windows SDK. Copy the product identity strings from Partner Center to the ignored local file `target/store-identity.json`. The keys are `Name`, `Publisher` and `PublisherDisplayName`, corresponding to Package/Identity/Name, Package/Identity/Publisher and Package/Properties/PublisherDisplayName.

~~~powershell
.\scripts\build-store.ps1 -Output target/store-out
cargo test --locked --features store render_store_previews -- --ignored
~~~

The script tests and builds the Rust desktop client with the `store` feature in a separate output directory. It checks runtime and service imports, packs and unpacks the MSIX, and verifies hashes, capabilities and executables. Only PulseMetrics.exe, icons, the manifest, license and Rust notices are shipped alongside package metadata. No .NET or WiX build is needed. The upload package is unsigned.

## Submission checklist

- Replace both sets of screenshots with the [English](Store.en-US.md) and [Chinese](Store.zh-CN.md) Store previews. Copy the rendered files from `target/store-msix-previews/en-US` and `target/store-msix-previews` to the corresponding `docs/store-images` language folders. Keep `docs/images` for the portable build.
- Check that a standard user can launch the app without installing anything else. Test English and Simplified Chinese, masked addresses, history and layout changes. Close the portable app first because both editions share a single-instance lock. They store preferences separately.
- Check the previous submission for outdated service requests and review notes. Keep only the capability below. Verify the two license links, privacy links, price and availability before submission. A local launch of the unpacked executable does not verify Store signing or upgrades.

## runFullTrust justification

Pulse Metrics is a native Rust Win32 desktop app. It uses a standard-user process to draw a taskbar overlay and detail windows with Win32 and GDI, read Windows performance counters and list local TCP connection counts. It needs runFullTrust to launch the desktop executable. The app does not elevate, install or connect to a service, install drivers or launch external installers. Support is available at https://github.com/wang2000star/windows-stats/issues and the developer website is https://wfz521.com/pulse/.

## Notes for certification

Version 0.15.4.0 reduces memory and handle use by avoiding unnecessary input method initialization in its read-only windows. The package contains only the standalone desktop client. The Store app does not use the optional components of the separately distributed portable edition. It runs as a standard user and retains static Visual C++ runtime linking. Launch Pulse Metrics from Start. Click CPU to view load and logical processor count, then Network to view total upload and download speeds and TCP connection counts by process. Right-click the bar to switch languages or exit. No account, administrator approval or external software is required.
