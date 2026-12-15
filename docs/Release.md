**Windows 11 x64** · [English guide](https://github.com/wang2000star/windows-stats/blob/v0.15.3/README.md) · [简体中文指南](https://github.com/wang2000star/windows-stats/blob/v0.15.3/README.zh-CN.md)

### What's new in 0.15.3

- Portable monitoring starts with an unchecked choice for CPU temperature and per-process network rates. Change it any time under **Enhanced monitoring**, even after an upgrade.
- The Store build runs without a service and shows total throughput and TCP connections by process. Both editions retain the static runtime fix.

### Licensing

- **Free for noncommercial use.** Commercial use, including internal business use, requires prior written permission or a valid paid commercial license. Public redistribution requires express authorization. [Read the license](https://github.com/wang2000star/windows-stats/blob/v0.15.3/LICENSE) or [ask about licensing](https://github.com/wang2000star/windows-stats/issues) without sharing confidential details.
- Right-click the bar and choose **About & licensing** to check your version and access the terms. The ZIP, sensor MSI and Store package include LICENSE.txt. No activation or online license checks are required.
- Previous copies retain their original terms. Third-party licenses remain unchanged.

### Install or upgrade

Download **Pulse-Rust-0.15.3-win-x64.zip** below. Compare its SHA-256 with the matching checksum using PowerShell `Get-FileHash`. The EXE and MSI are unsigned. Exit any older copy, extract the entire archive, then open **Pulse-Rust.exe**.

If you opt in and no service is installed, Pulse opens **Pulse.Thermal.msi** for administrator approval. Exit Pulse before updating an older service. Version 0.14.0 or newer is required for process rates. The service runs on demand as LocalSystem and stops after Pulse exits. No hardware drivers are installed.

---

### 0.15.3 更新

便携版首次启动时可勾选 CPU 温度和进程网速，默认关闭。右键「增强监控」可随时更改。商店版移除采集服务，保留整机网速和各进程 TCP 连接数。两版继续使用静态运行库。

### 许可

**非商业用途免费。** 商业使用（包括企业内部业务使用）须事先取得书面许可或购买有效的商业许可证。公开再分发须取得明确授权。[查看许可](https://github.com/wang2000star/windows-stats/blob/v0.15.3/LICENSE) · [授权咨询](https://github.com/wang2000star/windows-stats/issues)（公开可见，请勿提交敏感信息）。

右键监控条，选择「关于与授权」查看版本和许可说明。ZIP、采集服务 MSI 和商店包均包含 LICENSE.txt。无需激活或联网验证。已取得的旧版副本和第三方组件继续适用原有条款。

### 安装与升级

勾选增强监控后，若缺少服务，程序会打开随包的 `Pulse.Thermal.msi`，需要一次管理员确认。旧版服务仍可测温，使用进程网速请退出主程序后运行新版 MSI。服务以 LocalSystem 身份按需运行，主程序退出后停止。部分硬件或驱动可能不提供温度，安装包不会安装驱动。

升级前请右键退出旧版。程序和 MSI 未签名，建议用 PowerShell 的 `Get-FileHash` 对照随附的 SHA-256 文件核验压缩包。使用说明见包内 `QuickStart.txt`。
