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
