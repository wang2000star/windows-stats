# Pulse Metrics 商店版

面向 Windows 11 x64，使用原有 Rust 桌面程序和 Native AOT 采集服务。在合作伙伴中心选择 MSIX 或 PWA 应用。首次上传的 0.14.0.0 包已通过上传验证，三项受限能力需要批准。尚未提交认证。

## 构建

使用 PowerShell 7，准备好完整便携版构建工具和含 MakeAppx 的 Windows SDK。从合作伙伴中心的产品标识页取得以下三个字段，将其作为 JSON 字符串填入本地 `target/store-identity.json`。此文件不纳入 Git。

| JSON 键 | 对应字段 |
| --- | --- |
| Name | Package/Identity/Name |
| Publisher | Package/Identity/Publisher |
| PublisherDisplayName | Package/Properties/PublisherDisplayName |

~~~powershell
.\scripts\build-store.ps1
~~~

默认执行便携版完整构建和依赖许可检查，构建启用 store 功能的桌面程序，再生成并解开 MSIX 核对文件哈希。输出到 `发布\Store`。包内仅包含 GUI、服务、三个应用图标、清单与许可声明，不含 MSI、用户配置、调试符号和脚本。用于合作伙伴中心上传的 MSIX 没有本地签名，不能直接用来验证商店安装。

## 审核说明草案

| 能力 | 用途 |
| --- | --- |
| runFullTrust | Rust Win32 桌面窗口随任务栏显示，读取系统性能计数器并绘制图表。主程序以登录用户身份运行，不要求管理员权限。 |
| packagedServices | 安装同包的 PulseRustStoreSensors 按需服务。主程序只请求启动和查询服务，通过本机只读管道读取数据。服务在主程序断开后退出。 |
| localSystemServices | 服务在受支持设备上读取 CPU 封装温度，并在经典网络详情打开时订阅内存中的 Windows 网络事件。仅向对应客户端发送当前会话的进程标识、收发字节和采样状态。没有提权命令接口，不安装硬件驱动。 |

参考微软的[受限功能说明](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/app-capability-declarations)和[服务清单格式](https://learn.microsoft.com/en-us/uwp/schemas/appxpackage/uapmanifestschema/element-desktop6-service)。

## 验收

1. 使用受信任签名的测试包在没有便携版服务的干净设备上安装，普通用户打开 Pulse Metrics。确认 SCM 允许按需启动服务，关闭程序后服务停止，再次打开可恢复。在无硬件支持的设备上检查温度不可用时的网络面板。
2. 点击经典菜单栏网络项，观察进程下载和上传速率。关闭详情后确认 ETW 会话释放，CPU 温度继续更新。网卡地址默认遮挡。不要把 VPN 下的进程合计当作物理接口总量。
3. 验证更新、卸载和与便携版先后启动。两个版本使用不同的服务名、管道与 ETW 会话名，共用单实例限制。商店版不显示外部 MSI 安装入口和便携版注册表登录启动菜单。
4. 补全定价与可用性、属性、年龄分级、商店介绍和截图、提交选项及权限说明。包验证成功不代表权限已经批准。
