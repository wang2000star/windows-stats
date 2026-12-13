**Windows 11 x64** · [English guide](https://github.com/wang2000star/windows-stats/blob/v0.15.0/README.md) · [简体中文指南](https://github.com/wang2000star/windows-stats/blob/v0.15.0/README.zh-CN.md)

### What's new in 0.15.0

- Pulse now opens in **English**. Right-click the bar → **Language / 语言** to switch to Simplified Chinese or back to English. The preference survives restarts and layout resets. Upgrading from a version without this setting also starts in English.
- Open the classic Network panel to see TCP and UDP speeds for the five busiest process groups in your Windows session. IP and MAC addresses stay hidden until you choose **Show IP/MAC**. If rates are unavailable, Pulse shows TCP counts.
- The quick start, privacy policy and sensor guide are available in both languages.

### Install or upgrade

Download **Pulse-Rust-0.15.0-win-x64.zip** below. Compare its SHA-256 with the matching checksum using PowerShell `Get-FileHash`. The EXE and MSI are unsigned. Exit any older copy, extract the entire archive, then open **Pulse-Rust.exe**.

For supported CPU temperature sensors and per-process rates, install **Pulse.Thermal.msi** with administrator approval. Exit Pulse before updating an older service. Version 0.14.0 or newer is required for process rates. The service runs on demand as LocalSystem and stops after Pulse exits. No hardware drivers are installed.

---

### 0.15.0 更新

首次启动默认英文，旧版升级后也会使用英文。右键监控条，选择 **Language / 语言 → 简体中文** 即可切换，无需重启。重启或恢复默认布局都会保留选择。快速指南、隐私政策和温度服务说明现已提供中英文版本。

经典菜单栏的网络面板同时显示各活动物理网卡的实时下载、上传和链路速率，复用任务栏的同一次采样。IPv4 和物理地址默认遮挡，点击「显示地址」可临时查看。切换指标或关闭详情后恢复遮挡。安装新版服务后，按当前会话进程分别显示 TCP 和 UDP 的下载及上传速率。按同名进程合计，显示前五项。收起面板后停止进程流量采集。无有效速率时仍显示 TCP 连接数。

### 安装与升级

首次使用 CPU 封装温度时，请从 CPU 面板安装随包的 `Pulse.Thermal.msi`，需要一次管理员确认。旧版服务仍可测温，使用进程网速请退出主程序后运行新版 MSI。服务以 LocalSystem 身份按需运行，主程序退出后停止。部分硬件或驱动可能不提供温度，安装包不会安装驱动。

升级前请右键退出旧版。程序和 MSI 未签名，建议用 PowerShell 的 `Get-FileHash` 对照随附的 SHA-256 文件核验压缩包。使用说明见包内 `QuickStart.txt`。
