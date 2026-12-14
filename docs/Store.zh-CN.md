# Pulse Metrics

## 简短描述

在 Windows 11 任务栏查看 CPU、内存、显卡和网速，点击指标就能展开趋势和进程排名。

## 说明

非商业用途免费。商业使用（包括企业内部业务使用）须事先取得书面许可或购买有效的商业许可证。

电脑突然变慢，先看一眼任务栏。点击 CPU 查看各核心负载，打开内存面板找出占用较大的程序，或在经典网络面板里看看哪些进程正在下载和上传。

Pulse Metrics 每秒更新主要指标。把鼠标移到曲线上，可以回看最近 60 次采样。点击图钉固定面板，切换应用时也能观察负载变化。

右键监控条可调整显示项目、顺序和停靠位置。经典菜单栏、双排图标等六种样式可选，支持浅色和深色外观。按住 Ctrl 拖动可自由摆放，按 Esc 收起详情。默认使用英文，右键点击监控条，在「Language / 语言」中选择简体中文。

适用于 Windows 11 x64。安装随包的本机采集服务可能需要管理员确认。主程序使用普通权限。部分温度、电池、显卡和磁盘读数取决于硬件及驱动。进程网速仅统计当前登录会话，可能与网卡总量不同。服务不可用时，网络面板可显示 TCP 连接数。

无需账户。监控数据留在本机。点击「测试网关」才会向本地网关发送测试请求。截图使用示例数据。

## 其他许可条款

https://wfz521.com/pulse/zh-CN/license-1.0.html

## 截图说明

1. 处理器负载、封装温度和高占用进程，含 1、5、15 分钟平均占用。
2. 网络上下行曲线和当前会话中按进程汇总的 TCP、UDP 速率。
3. 浅色模式下查看可用内存、系统提交量及进程专用工作集。
4. 查看最忙的 GPU 引擎、专用和共享显存及活跃进程。

## 链接

- [隐私政策](https://github.com/wang2000star/windows-stats/blob/main/PRIVACY.md)
- [支持](https://github.com/wang2000star/windows-stats/issues)
- [项目主页](https://github.com/wang2000star/windows-stats)

## Notes for certification

Resubmission for 10.2.4.1 and 10.6.3 (0.15.2.0). PulseMetrics.exe now links the Visual C++ runtime statically. Neither the client nor the packaged sensor service imports VCRUNTIME140.dll. Please test on Windows 11 x64 without installing the Visual C++ Redistributable. Please also review the three pending restricted capabilities described below.

No account or credentials are required. Start Pulse Metrics from Start. The monitor appears next to the taskbar or near the top of the main display. Click CPU to see load and package temperature. Open the network panel in the classic layout and allow several seconds for per-process rates. Use an active application to generate traffic. Click the pin to keep the panel open. Press Esc to dismiss it. Right-click the bar and choose the exit command to stop monitoring. Temperature availability depends on the CPU and driver. Missing readings are shown as unavailable. The app does not install a hardware driver.

### runFullTrust

The Rust Win32 client draws a compact desktop monitor using GDI, reads Windows performance counters and local process names, and queries and starts its own packaged service. It runs as the signed-in user without elevation. It does not execute user-provided commands.

### packagedServices

The package contains one manual-start Windows service, PulseRustStoreSensors. This isolates privileged sensor access from the desktop UI. It starts on demand and stops when the client disconnects. Local output-only named pipes deliver readings. There is no inbound command or file path interface.

### localSystemServices

The service needs privileged access for CPU package temperature on supported hardware and for real-time Windows kernel network event collection. Network tracing runs only while classic network details are open. The service aggregates TCP and UDP byte counts in memory and filters by client session before reporting. It verifies that the network client is the same process as the sensor client. No packet contents, endpoints or raw traces are written to disk or sent to the developer.
