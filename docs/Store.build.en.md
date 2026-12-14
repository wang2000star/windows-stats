# Building Pulse Metrics for Microsoft Store

**English** · [简体中文](Store.md) · [Readme](../README.md)

We withdrew 0.15.0.0. Starting with 0.15.1.0, the package includes LICENSE.txt. Set the additional license terms in each Store listing to the corresponding language's license URL and retain third-party notices. Follow the [release checks and website cleanup steps](../download-site/README.md) for each release.

## Packaging

Install the [full build prerequisites](../README.md#build-from-source) and MakeAppx from the Windows SDK. Copy the product identity strings from Partner Center to the ignored local file `target/store-identity.json`. The keys are `Name`, `Publisher` and `PublisherDisplayName`, corresponding to Package/Identity/Name, Package/Identity/Publisher and Package/Properties/PublisherDisplayName.

~~~powershell
.\scripts\build-store.ps1 -Output target/store-out
cargo test --locked --features store render_store_previews -- --ignored
~~~

The script builds the portable package and notices, checks and compiles the Store client, packs the MSIX, unpacks it and compares file hashes. The unsigned upload package includes the desktop client, sensor service, icons, manifest and notices. It excludes personal settings, scripts and the portable MSI.

Review the synthetic previews under `target/store-previews/en-US` and `target/store-previews` before copying them to the corresponding language folders under `docs/images`. See the [English listing](Store.en-US.md), [Chinese listing and reviewer notes](Store.zh-CN.md) and [privacy policy](../PRIVACY.en.md).

## Verification

Version 0.15.1.0 failed to launch without VCRUNTIME140.dll (10.2.4.1). Microsoft deferred its restricted capability review (10.6.3). Starting with 0.15.2.0, both Rust clients use static CRT linkage via `.cargo/config.toml`. Build from the repository root. The scripts use Visual Studio DUMPBIN to check client and service imports. Retest on a Windows 11 x64 image without the Visual C++ Redistributable and include the [updated certification notes](Store.zh-CN.md#notes-for-certification) with the capability justifications.

Use a trusted test-signed copy on a test device to check installation, updates, removal, startup as a standard user, language switching and service shutdown. The Store build uses PulseRustStoreSensors and its own pipes and ETW session. It shares the single-instance limit with the portable build and omits the portable MSI and registry startup menu. Check that traffic collection stops when Network closes, that unavailable temperatures degrade gracefully and that addresses are masked in both languages.

The app requests runFullTrust for its Win32 UI, packagedServices for its on-demand service and localSystemServices for sensor and network access. The 0.14.0.0 local test used a development certificate on Windows 11 with the portable service stopped. It did not verify a Store-signed upgrade or a clean machine.
