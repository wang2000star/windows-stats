# Pulse Metrics 商店版

[English](Store.build.en.md) · **简体中文**

面向 Windows 11 x64。从 0.15.3.0 起仅打包 Rust 桌面程序，不构建、安装或连接采集服务。主程序以普通用户身份运行。保留 LICENSE.txt 和 Rust 第三方声明，按[版本核对步骤](../download-site/README.md)同步。

## 构建

使用 PowerShell 7，准备好 Rust stable（x86_64-pc-windows-msvc）、Clippy、Visual Studio 构建工具和含 MakeAppx 的 Windows SDK。从合作伙伴中心的产品标识页取得以下三个字段，将其作为 JSON 字符串填入本地 `target/store-identity.json`。此文件不纳入 Git。

| JSON 键 | 对应字段 |
| --- | --- |
| Name | Package/Identity/Name |
| Publisher | Package/Identity/Publisher |
| PublisherDisplayName | Package/Properties/PublisherDisplayName |

~~~powershell
.\scripts\build-store.ps1
cargo test --locked --features store render_store_previews -- --ignored
~~~

脚本独立编译商店版，检查运行库和服务相关导入，解包核对哈希、权限和可执行文件。输出到 `发布\Store`。上传包未签名，解包运行无法验证商店签名、安装和升级。

## 提交前核对

1. 退出便携版。两版共用单实例锁，设置分别存放。用普通账户检查 CPU 负载和逻辑处理器数量、整机网速、进程 TCP 连接数、地址遮挡、历史曲线和中英文切换。确认没有安装提示、服务进程、CPU 封装温度或进程网速入口。
2. 对照 [英文](Store.en-US.md) 和 [中文](Store.zh-CN.md) 文案。英文截图来自 `target/store-msix-previews/en-US`，中文来自 `target/store-msix-previews`，分别保存到 `docs/store-images/en-US` 和 `docs/store-images/zh-CN`。官网和 GitHub 继续使用 `docs/images`。
3. 替换旧包及两种语言的文案和截图。移除原服务权限复议理由，核实只剩 runFullTrust，使用[新版权限理由与复测步骤](Store.build.en.md#runfulltrust-justification)。检查隐私、支持、许可条款链接及免费发行设置。
