# Workspace 开发索引

## 应用与共享能力

应用入口负责启动、窗口、导航与功能组合。业务能力在各应用的 `crates/` 下实现，依赖方向从入口指向功能 crate。跨应用能力放在仓库根目录的 [crates](../../crates/)。

| 应用 | 功能边界 |
| --- | --- |
| [Feiwen](../../app/feiwen/README.md) | `feiwen-data` 提供数据库与目录服务，`feiwen-fetch` 负责抓取和写入，`feiwen-query` 负责查询与结果展示。 |
| [HTTP Client](../../app/http-client/README.md) | `http-client-core` 负责传输与原始响应，`http-client-request` 负责编辑、校验与发送，`http-client-response` 负责预览和保存。 |
| [Novel Download](../../app/novel-download/README.md) | `novel-download-feature` 负责表单、源解析、下载与输出。 |

Gupi 的应用设计见[独立仓库的开发文档](https://github.com/suxiaoshao/gupi/tree/main/docs/dev)。

## 共享库指南

- [Operation](../../crates/gpui-operation/docs/guide.zh-CN.md) 管理异步操作、重试和迟到结果。
- [Store](../../crates/gpui-store/docs/guide.zh-CN.md) 负责状态读取、选择和订阅。
- [Form](../../crates/gpui-form/docs/guide.zh-CN.md) 管理编辑会话与校验，配套提供[派生宏](../../crates/gpui-form-macros/docs/guide.zh-CN.md)和[控件适配器](../../crates/gpui-form-gpui-component/docs/guide.zh-CN.md)。
- [Heatmap](../../crates/gpui-heatmap/README.zh-CN.md) 展示连续日期的活动数据。

## 开发与验证

[项目约定](../../AGENTS.md)说明工具链和验证方式。[HTTP Client Test Server](../../crates/http-client-test-server/docs/README.md) 提供本地重定向验证示例。需要跨模块记录设计时，参照[开发文档规范](../../.agents/skills/implementation-plan-design/references/documentation-layout.md)。

### 依赖基线

[根 manifest](../../Cargo.toml)将 Kit、Component 和 Assets 固定为 1.2.0，直接使用官方 GPUI 0.3.0。应用统一从 `gpui_kit` 接入；Kit 内部仍可使用 `gpui-pre-macros`，它和官方 GPUI 的宏不引入第二套窗口运行时。升级时用 `cargo tree --locked -e features -i gpui@0.3.0` 按发行目标核对已启用的后端，用 `cargo tree --locked --target all -d` 核对跨目标与可选依赖。

Linux 三个应用都经无障碍和门户组件使用 zbus 5.x，并经凭据存储或门户组件使用 6.x。两代由上游约束决定，保留各自安全修复，Cargo.lock 内 zbus 5.x 至少为 5.19.2、6.x 至少为 6.10.0、zvariant 至少为 5.15.2。macOS 和 Windows 的普通应用依赖不走这几条 D-Bus 路径。`syn` 1/2/3 分别见于部分派生宏、常用过程宏和 Form 派生。Windows 绑定随各平台依赖保留各自版本。

[Nix 开发环境](../../flake.nix)从同一频道提供三个 devShell，并共用 [Rust 工具链声明](../../rust-toolchain.toml)。CMake、Vulkan Headers/Loader 和 FreeType 使用覆盖。Linux 的 Fontconfig 2.19 用 Meson/Ninja 构建，离线运行测试，保留系统字体配置与缓存路径。频道配方跟上版本后再移除对应覆盖。Nix 的 Apple silicon 开发环境使用 macOS 14.0 部署目标和 14.4 SDK。发行包按各平台原生打包流程生成，macOS 最低系统从包内 Mach-O 的部署目标核对。
