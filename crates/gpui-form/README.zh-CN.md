# gpui-form

[English](README.md) | [简体中文](README.zh-CN.md)

`gpui-form` 为一个 GPUI 编辑页面提供一份类型化 Rust draft、校验，以及可安全保存的 snapshot。`Form<M>`
是一次编辑 session，而不是第二份应用 store：页面持有持久化、加载和展示；Form 持有 current draft、baseline、
validation fact 与动态字段的 session-local 位置。

## 添加 crate

```toml
[dependencies]
anyhow.workspace = true
gpui.workspace = true
gpui-component.workspace = true
gpui-form.workspace = true
gpui-form-gpui-component.workspace = true
```

component crate 是可选的，但通常用它连接标准 `gpui-component` input。以下示例使用这些 import：

```rust,ignore
use std::{collections::HashSet, sync::Arc};

use gpui::{AppContext as _, Context, Entity, Subscription, Window};
use gpui_component::{
    checkbox::Checkbox,
    form::field,
    input::{Input, InputState},
};
use gpui_form::{
    Form, FormEvent, FormSchema, Prepared, ValidationMessage,
    ValidationRequest, ValidationSink, ValidationTrigger, ValidationRule,
};
use gpui_form_gpui_component::{FormInput, FormIntegerInput, IntegerInputState};
```

## 一张完整的小表单

### 描述 draft

```rust,ignore
#[derive(Clone, Debug, PartialEq, FormSchema)]
struct ProviderDraft {
    #[form(required, validate(on_blur, on_submit))]
    name: String,

    #[form(validate(on_submit))]
    retry_limit: u32,

    enabled: bool,
}
```

`FormSchema` 会创建可复用的静态 descriptor，例如 `ProviderDraft::NAME`。descriptor 只包含 schema
metadata 与 typed access；它不会保留 form entity、value、subscription 或 native control。root descriptor
也是 total path：get 总能 resolve；set 返回 Result，防止结构替换丢失未解析草稿。

### 创建编辑 session

Form::new 创建 session；with_rules 显式注册规则并返回配置 Result：

```rust,ignore
let form: Entity<Form<ProviderDraft>> = cx.new(|_| {
    Form::new(ProviderDraft {
        name: String::new(),
        retry_limit: 3,
        enabled: true,
    })
    .with_rules(ProviderValidator::new(reserved_names).rules()).expect("valid rules")
});
```

同一份 schema 可以创建多个独立 session，并拥有不同 validator data。更新应用 catalog 不会改写 Form；当
外部事实会影响规则时，catalog owner 显式请求校验。

### 编写 validator

校验使用普通的类型化路径。通过 `resolve_in(&request)` 解析枚举分支或可选值，通过 `request.try_get(&path)` 读取动态路径的值。

校验会收到一个自洽的 snapshot。通过 request 读取 model，并把 issue 附着到精确的 typed path：

```rust,ignore
struct ProviderValidator {
    reserved_names: Arc<HashSet<String>>,
}

impl ProviderValidator {
    fn new(reserved_names: Arc<HashSet<String>>) -> Self {
        Self { reserved_names }
    }
}

impl ProviderValidator {
    fn rules(self) -> Vec<ValidationRule<ProviderDraft>> {
        vec![ValidationRule::new("ProviderValidator", move |request, out| self.validate(request, out))
            .dependency(ProviderDraft::ROOT)]
    }

    fn validate(
        &self,
        request: ValidationRequest<'_, ProviderDraft>,
        out: &mut ValidationSink<'_, ProviderDraft>,
    ) {
        let model = request.model();

        if request.includes(&ProviderDraft::NAME)
            && self.reserved_names.contains(model.name.trim())
        {
            out.at(ProviderDraft::NAME).error(
                "provider-name-reserved",
                ValidationMessage::key("provider-name-reserved"),
            );
        }
    }
}
```

业务校验默认在 `Submit` 时运行。schema 声明 `Mount`、`Change` 或 `Blur` 规则后，才会启用相应 trigger。
catalog 或其他外部依赖变化时使用 `ValidationTrigger::External`；它和 `DynamicPath` 没有关系。

### 连接控件并重绘页面

普通控件直接使用内置 adapter。它们自行订阅 Form，并处理两个方向的同步：

```rust,ignore
struct ProviderPage {
    form: Entity<Form<ProviderDraft>>,
    form_observer: Subscription,
    name_input: FormInput,
    retry_limit_input: FormIntegerInput<u32>,
}

impl ProviderPage {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> anyhow::Result<Self> {
        let form = cx.new(|_| Form::new(ProviderDraft {
            name: String::new(),
            retry_limit: 3,
            enabled: true,
        }));

        let name_input = FormInput::new(
            &form,
            ProviderDraft::NAME,
            |window, cx| InputState::new(window, cx).placeholder("Provider name"),
            window,
            cx,
        );
        let retry_limit_input = FormIntegerInput::new(
            &form,
            ProviderDraft::RETRY_LIMIT,
    "budget-editor",
            |window, cx| IntegerInputState::new(window, cx).min(0u32).max(10u32),
            window,
            cx,
        )?;

        // 这里只负责重绘页面，不是让控件保持同步所必需的订阅。
        let form_observer = cx.observe(&form, |_, _, cx| cx.notify());

        Ok(Self { form, form_observer, name_input, retry_limit_input })
    }
}
```

`FormInput`、`FormIntegerInput`、`FormSelect` 和 `FormCombobox` 自己持有 binding 与 native subscription。
页面 observer 只用于渲染 error、dirty state 或按钮可用性等页面状态。

无状态 callback 也显式把 Form 传给同一个 descriptor：

```rust,ignore
let enabled = ProviderDraft::ENABLED;
let checked = enabled.get(&self.form, cx);
let form = self.form.clone();

Checkbox::new("provider-enabled")
    .checked(checked)
    .on_click(move |checked, _, cx| {
        enabled.set(&form, *checked, cx).unwrap();
    });
```

## 校验、保存并有条件地 rebase

`prepare` 会对一个 snapshot 运行 submit validation。成功时返回 `Prepared<M>`，其中同时包含值和
session-bound `FormVersion`：

```rust,ignore
struct SaveProvider(ProviderDraft);

impl From<ProviderDraft> for SaveProvider {
    fn from(draft: ProviderDraft) -> Self {
        Self(draft)
    }
}

let prepared: Prepared<ProviderDraft> = self.form.update(cx, |form, cx| {
    form.prepare(cx)
})?;

let (version, request) = prepared
    .map(SaveProvider::from)
    .into_parts();
self.start_save(version, request, cx);

// 页面持有的 async completion callback 中：
let applied = self.form.update(cx, |form, cx| {
    form.rebase_if_current(version, canonical_saved_model, cx)
});
if !applied {
    self.show_saved_while_editing_notice(cx);
}
```

`Prepared::map` 会保留同一个 version。用户在 prepare 后继续编辑，或 version 属于另一个 session 时，
`rebase_if_current` 不会改变任何内容。保存、retry、notification 和错误展示仍由应用负责。

## 嵌套与动态数据

嵌套 schema 使用 `#[form(child)]`，结构化 collection 使用 `#[form(items)]`。下面这个完整的递归
model 不包含 Form 专用 ID：

```rust,ignore
#[derive(Clone, PartialEq, FormSchema)]
struct QueryDraft {
    #[form(child)]
    filters: FilterGroup,
}

#[derive(Clone, PartialEq, FormSchema)]
struct FilterGroup {
    title: String,
    #[form(items)]
    children: Vec<FilterNode>,
}

#[derive(Clone, PartialEq, FormSchema)]
enum FilterNode {
    Condition(FilterCondition),
    Group(FilterGroup),
}

#[derive(Clone, PartialEq, FormSchema)]
struct FilterCondition {
    value: String,
}

let query_form = cx.new(|_| Form::new(QueryDraft {
    filters: FilterGroup {
        title: "All articles".into(),
        children: Vec::new(),
    },
}));

let title = QueryDraft::ROOT
    .then(QueryDraft::FILTERS)
    .then(FilterGroup::TITLE);
let value: String = title.get(&query_form, cx);
title.set(&query_form, "Recent articles".into(), cx).unwrap();
```

item、enum case 和 `Option::Some` 位置是 dynamic。Form 生成它们的 identity；调用方不生成 ID，也不按数组
下标导航。针对当前 Form resolve case 或 optional payload。未激活的 case/option 返回 `Ok(None)`；起点已
retire 则返回 `Err(ResolveError)`：

```rust,ignore
let children = QueryDraft::ROOT
    .then(QueryDraft::FILTERS)
    .then(FilterGroup::CHILDREN);
let node = children.append(
    &query_form,
    FilterNode::Condition(FilterCondition { value: String::new() }),
    cx,
)?;
let key = node.key(); // item 仍 active 时稳定的 UI identity

let condition = node
    .case(FilterNode::CONDITION)
    .resolve(&query_form, cx)?;

if let Some(condition) = condition {
    let value = condition.then(FilterCondition::VALUE);
    let current: String = value.try_get(&query_form, cx)?;
    value.try_set(&query_form, "Rust".into(), cx)?;
}
```

使用 `children.items(&query_form, cx)` 枚举已有 item。每个返回的 `ItemPath` 都是类型化的，并携带
Form 持有的当前位置。

同父级重排保留 item path。删除、替换、case/optional 重建、whole-form replacement 与 cross-parent move 会使
受影响的 dynamic path retire；它们不会在看起来相同的位置复活。

## 需要时观察语义变化

大多数页面只需 `cx.observe` 来重绘。tree reconciler 或其他 cross-field owner 可以订阅语义化 Form event，
并查询自身的 typed target 是否受影响：

```rust,ignore
let subscription = cx.subscribe(&form, |_, _, event, cx| {
    if let FormEvent::ModelChanged(change) | FormEvent::SessionChanged(change) = event {
        let children = QueryDraft::ROOT
            .then(QueryDraft::FILTERS)
            .then(FilterGroup::CHILDREN);
        let impact = change.impact(&children);

        if impact.structure_changed() {
            cx.notify(); // 重新枚举 row
        } else if impact.value_changed() {
            cx.notify(); // 重新读取已有 value
        }
    }
});
```

整体设置一个值并改变其内部拓扑时，`structure_changed()` 对替换路径、其祖先和后代均返回 true。
追加或重排等原地集合编辑会在集合路径及其祖先上报告结构变化。

`PathImpact` 也会报告 retirement。仅 validation 的变化以 `FormEvent::ValidationChanged` 单独到达；它不表示
必须重新设置 native control value。

## 继续阅读

- [使用指南](docs/guide.zh-CN.md)：lifecycle operation、validation、submission、recursive collection 与
  event handling。
- [宏使用指南](../gpui-form-macros/docs/guide.zh-CN.md)：schema declaration、enum case 与编译期
  diagnostic。
- [Component adapter 使用指南](../gpui-form-gpui-component/docs/guide.zh-CN.md)：内置控件及 custom
  control binding API。


## 字段级领域合并

在字段上声明 `#[form(merge = merge_overrides)]`，定制它在
`rebase_preserving_edits` 中的合并。纯函数接收基线/本地/远端存储值，返回
`FieldMerge::merged(candidate)` 或 `FieldMerge::conflicted(candidate)`，也可与
`child`、`items` 一起声明。Form 在同一事务中安装所有候选，始终保存原始远端基线。
存在未解析草稿的字段会整字段保留本地值，并在本轮刷新跳过 hook。身份、冲突和基线规则见
[字段合并指南](docs/guide.zh-CN.md#字段级领域合并)。

## 映射编辑的接纳时更新

共享复合字段的部分编辑器返回 `EditResult::update(...)`，一次性、可失败的闭包在接纳时
变换最新存储值；`Parsed` 仍是整值替换。失败将原输入保存为来源编辑器草稿，成功保留其他
编辑器的草稿与排队输入。穷举匹配 `EditResult` 的调用方需处理 `Update`。
详见[映射更新契约](docs/guide.zh-CN.md#映射编辑的接纳时更新)。

## 按编辑器查询和弃稿

`form.editor_status(path, editor_key)` 读取已接纳草稿与来源问题，控件卸载、继承 key 消失后
也可查询。明确放弃单个来源用 `form.discard_editor_draft(path, editor_key, cx)`，
其他编辑器的草稿和排队输入保留。映射 binding、writer 和适配器提供转发入口。
详见[按编辑器查询和弃稿](docs/guide.zh-CN.md#按编辑器查询和弃稿)。

## 编辑会话迁移（#248）

旧 Validator 入口已删除；with_rules 显式注册规则依赖并返回 Result。Form 持有未解析草稿与原生编辑票据。Total set 返回 Result；replace/reset/rebase 强制 DraftPolicy 并返回生命周期报告。刷新用 rebase_preserving_edits 原子保留本地编辑并报告冲突。数字构造函数新增稳定 editor key；FormMappedInput 提供存储/展示映射。签名、路径基线/dirty 和迁移详情见[指南](docs/guide.zh-CN.md)。
