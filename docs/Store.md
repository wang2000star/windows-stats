# Pulse Metrics 商店版

[English](Store.build.en.md) · **简体中文**

面向 Windows 11 x64，使用 Rust 桌面程序和 Native AOT 采集服务。0.15.0.0 已撤回。从 0.15.1.0 起，包内含 LICENSE.txt。提交前核实两种语言的「其他许可条款」各自指向对应的许可页面，保留第三方许可声明。按[版本核对与官网清理步骤](../download-site/README.md)同步。

从 0.15.0.0 起，MSIX 声明 en-US 和 zh-CN 两种语言。商店文案见 [English](Store.en-US.md) 和 [简体中文](Store.zh-CN.md)。使用 `cargo test --locked render_store_previews -- --ignored` 生成示例图，英文输出到 `target/store-previews/en-US`，中文输出到 `target/store-previews`，确认后分别更新 `docs/images/en-US` 和 `docs/images/zh-CN`。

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

0.15.1.0 在缺少 VCRUNTIME140.dll 的设备上无法启动，触发 10.2.4.1。微软暂缓处理受限权限申请（10.6.3）。从 0.15.2.0 起，两个 Rust 客户端通过 `.cargo/config.toml` 静态链接运行库。请在仓库根目录构建，脚本会用 Visual Studio 的 DUMPBIN 检查客户端和服务。复测请使用未安装 VC++ 可再发行组件的 Windows 11 x64 测试机，保留三项权限说明。不要从日常使用的电脑上删除运行库。

[简体中文商品介绍、截图说明和英文审核资料](Store.zh-CN.md) · [隐私政策](../PRIVACY.md)

在项目根目录运行 `cargo test --features store --locked render_store_previews -- --ignored` 可在 `target/store-previews` 生成中英文各四张 1600 × 1440 的 PNG。测试调用桌面程序的 GDI 渲染代码，使用示例数据和程序生成的背景，不读取用户桌面、进程列表或配置文件。截图生成逻辑仅编入测试程序。

### 本地安装复测

仅在已审查、可信的本地源码和构建上测试。先确认本机没有安装商店版。以普通用户从项目根目录运行 PowerShell 7，按 Windows 提示确认一次管理员权限。

~~~powershell
.\scripts\test-store.ps1 -Package '.\发布\Store\PulseMetrics-0.15.2.0-x64.msix'
~~~

测试使用单独的 MSIX 副本和限时开发证书。签名后删除私钥。部署进程临时信任该证书，安装后由普通用户验证启动、退出、测温和进程网速。测试会短暂关闭本项目发布目录下的便携版主程序，结束时卸载测试包、移除临时信任并恢复便携版。若测试期间系统意外中断，请核对已安装的应用及本机 TrustedPeople 中对应的测试证书指纹。

2026 年 12 月 13 日在 Windows 11 23H2 上验证了 0.14.0.0 开发签名副本。包状态为 Ok，手动启动的服务随主程序开启、关闭。温度和流量测试均通过，退出后已核对清理结果。测试机同时安装有独立版服务，测试期间该服务已停止。商店签名包、无独立版服务的干净设备及跨版本更新仍待验证。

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
