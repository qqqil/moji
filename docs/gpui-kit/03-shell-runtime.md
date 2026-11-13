# gpui-shell 脚本运行时评估

> 结论先行：**部分可行（partly yes）**。gpui-shell 今天已经能完整承载一篇「窗口内全部 UI + 业务逻辑」的 JavaScript 应用：状态、事件、异步 `fetch`、`localStorage`、Dialog/Toast、Dock 面板、主题 token 都在脚本侧可用；`cargo run -p gpui-shell -- run <dir>` 就是端到端可跑的纯脚本整应用路径（README.md:31-36）。但**文件选择对话框、SQLite、原生菜单、多窗口、拖放、进程内数据库**这些能力在 `crates/shell/src` 里不存在或未绑定，必须留在 Rust 宿主里（或继续依赖现有的 Node 服务端）。因此「墨记」的正确形态是**混合架构**：Rust 壳 + JS 视图，而不是「把 React 整体翻译成 JS 脚本」。
>
> 引用约定：文中所有 `crates/...:行号`、`examples/...:行号`、`docs/...:行号` 均指只读仓库 `/home/andy/work/github/gpui-kit`；`src/...:行号` 指本仓库「墨记」。文中不发明任何方法或全局：凡源码中查不到的，统一在 §8.5「未确认/不存在」中列出。

---

## 0. 一页结论

| 问题 | 答案 | 依据 |
| --- | --- | --- |
| 今天能否用 JS 写整个应用的 UI？ | **能**，单窗口、单视角 | `run <dir>` 加载入口模块并挂载默认导出的 View 类（crates/shell/README.md:75-100；host.rs:35 `ENTRY="main.js"`） |
| 是否需要 HTML/CSS/DOM/Node？ | **不需要，也没有** | README.md:15-23「不是 Electron 或 Tauri，无 DOM、无 HTML/CSS、无 Node」 |
| 状态与重渲染模型？ | 显式 `cx.notify()` + 渲染快照，不是 VDOM 也不是自动依赖追踪 | view.rs:1-20；docs/gpui-shell.md:1561-1583 |
| 能否调墨记现有 REST API？ | **能**，但必须在 manifest 里声明 scoped HTTP grant，默认全拒绝 | capability.rs:30-65；standard/fetch.rs:206-226 |
| 本地 token 存储？ | **能**，`localStorage`/`sessionStorage`，与 Web 同 API | typings.rs:3839-3884；host.rs:804-900 |
| Markdown 预览？ | **能**，原生 `TextView.markdown(id, text)` | engine/quickjs/mod.rs:7195-7197；typings.rs:2577-2587 |
| 文件导入/导出（系统文件对话框）？ | **脚本层不能**：`crates/shell/src` 没有绑定；但 GPUI 核心有 `App::prompt_for_paths`（gpui-pre 0.3.12 `src/app.rs:2032`），可由 Rust 宿主经 `HostModule` 暴露给脚本 | 脚本 API 面 grep 无 `open_file`/`rfd`/`FileDialog`；宿主补法见 §6.3/§8.2 |
| SQLite？ | **不能**，没有 DB 绑定 | `crates/shell/src` 无 sqlite 依赖（Cargo.toml:1-120） |
| 成熟度？ | M0 可行性基线，接口不保证稳定 | README.md:30-36；docs/gpui-shell.md:3-6 |

---

## 1. 定位：它是什么，不是什么

### 1.1 两个目标

`gpui-shell` 的**首要目标是插件扩展**：宿主编译一次、发布一次，之后新面板/新工具/新业务逻辑以脚本形式进入同一进程，不需要重编译、不需要重新分发二进制（crates/shell/README.md:6-13）。

**次要目标才是「用 JavaScript 写整个应用」**，而且它同时是插件的开发方式：先让脚本独立跑起来，再挂进宿主（README.md:11-13）。理解这个优先级很重要——它解释了为什么很多能力是「宿主给了才有」，以及为什么插件模型（manifest、发现、授权）比「整应用运行时」更完整。

### 1.2 非目标

它明确**不是** Electron / Tauri：界面不是网页，没有 DOM、没有 HTML/CSS、没有 Node.js；`WebView` 组件可以把一个网页作为布局中的一个元素（像图片一样），但应用本身从不经过浏览器引擎绘制。脚本**从不渲染**：它把界面描述一次，之后每一帧由 Rust 把这份描述重放成真实 GPUI 元素（README.md:15-23）。

由此得出三条硬约束，评估任何移植方案时都成立：

1. **没有 CSS**。样式是 GPUI 的 FluentBuilder 方法链（`.h(32)`、`.px(14)`、`.items_center()`、`.rounded(6)`），颜色用语义 token（`.bg(cx.theme().colors.primary)`）（README.md:40-63）。
2. **没有 npm 生态**。无 `node_modules` 解析（除非用 Git 依赖，见 docs/gpui-shell.md:3019 起的 manifest `dependencies`）；无 `require`，只有 ES module import（sandbox.rs:226-247 把 `require` 做成抛错的桩）。
3. **没有常驻渲染循环的 JS**。`render` 只在失效时进入 VM，干净帧复用已发布的快照（view.rs:1-20）。

### 1.3 分层

```
gpui / gpui-base        元素模型、布局、绘制、输入、文本编辑、Dock 行为
      ▲
gpui-shell (crates/shell)  QuickJS VM、渲染协议、能力/策略、存储、Dock 绑定、CLI
      ▲
script ("gpui-kit" / "gpui-base" / "gpui-component")
```

`lib.rs` 里的公开面解释了这个分层：脚本面通过「host_modules + policy」配置能触达什么，`root`/`view`/`snapshot` 是窗口与视图，`engine` 是引擎接缝，`spec`/`materialize`/`style`/`a11y` 属于内部表示（crates/shell/src/lib.rs:23-60）。

### 1.4 与 Electron/Tauri 的能力对照（会影响移植预期）

| 维度 | gpui-shell | 对墨记的含义 |
| --- | --- | --- |
| 界面技术 | GPUI 原生元素 + Fluent 样式链 | 现有 `styles.css` 全部不能用，需要逐项翻译成 token + 方法链 |
| 前端框架 | 无 React/Vue；`View` 基类 + 手写状态 | `useState`/`useEffect`/useRef 需要改成普通字段 + `cx.notify()` |
| 包管理 | 无 npm；只有内置模块 + Git 依赖 | `marked`、`dompurify`、`lucide-react` 都不可用；分别用 `TextView.markdown`、原生转义/无 HTML、SVG 资源替代 |
| 系统能力 | 能力门控的 fs / HTTP / TCP / WS / process / 剪贴板 | 足够调 REST、读写用户文件、跑子进程 |
| 文件对话框 | **无** | 导入/导出必须由 Rust 宿主补 |
| 多窗口/原生菜单 | **无** | 单窗口应用；菜单需 Rust 侧或应用内自绘 |

---

## 2. 运行时架构

### 2.1 模块地图（`crates/shell/src`）

| 模块 | 职责 | 关键位置 |
| --- | --- | --- |
| `lib.rs` | 宿主可用面：`init`、`set_*`、`export_module`、类型重导出 | lib.rs:23-60、294、305、450 |
| `engine/mod.rs` | **引擎接缝**：只暴露 `ShellRuntime` 等少数句柄 | engine/mod.rs:14-40 |
| `engine/quickjs/` | 唯一实现（QuickJS）；`mod.rs` 是主体 12k 行 | engine/quickjs/mod.rs:5711 起是 JS prelude |
| `host.rs` | CLI（`run/dev/new/check/types/list/agents/bundle`）、窗口启动、默认授权 | host.rs:399-484、600-706、793-830 |
| `runtime.rs` | 应用代际、退出请求、失败界面 | runtime.rs:464-520、137 |
| `materialize.rs` | 把 Spec 树物化成 GPUI 元素（纯 Rust，无 VM） | materialize.rs:1-60 |
| `snapshot.rs` | `RenderSnapshot`：一次脚本渲染的冻结描述，可跨多帧复用 | snapshot.rs:1-80 |
| `view.rs` | `ScriptView`：脚本视图 ↔ GPUI `Render` 的桥 | view.rs:1-90 |
| `spec.rs` | 元素描述 arena、回调 id、模板 | spec.rs（1930 行） |
| `scope.rs` | `CallScope`/`ScopePhase`：一次 Rust→JS 调用的合法上下文 | scope.rs:1-90 |
| `capability.rs` | `Capabilities`、`HttpRequestGrant`、`ExecuteGrant` | capability.rs:21-400 |
| `policy.rs` | 每个应用/插件的授权 + 模块注册表 + 存储归属 | policy.rs:1-120、117-271 |
| `storage.rs` | `localStorage` 的实现（后台线程落盘） | storage.rs:41-44、231 |
| `process.rs` | 有界子进程（30s / 8MiB） | process.rs:34-48 |
| `dock.rs` | `ScriptPanel` / `ScriptDockSkin` / dock 命令（引擎无关半） | dock.rs:1-45、219、386、492、796 |
| `component_registry.rs` | 组件目录：描述符、构造器、状态、物化 | component_registry.rs:206-260、1793、2092 |
| `typings.rs` | `gpui-kit.d.ts` 生成（5417 行） | typings.rs:99-105、184-360 |
| `plugin.rs` | manifest、`PluginManager`、整应用 `load/try_load/check` | plugin.rs:62、88、1471、1485、1513 |
| `watch.rs` | 热重载的文件监视与视图重建 | watch.rs:1-20、296-410 |

### 2.2 关键 Rust 类型与入口

- `ShellRuntime`：一个 VM 的所有者，`Rc` + 内部可变，非 `Send/Sync`；`new(cx)` 建默认运行时，`new_isolated()` 建额外 VM（engine/quickjs/mod.rs:1365、1576-1621）。
- `LoadedApplication`：一次已加载但未挂载的应用；单次挂载语义，外来 runtime 被拒绝（engine/quickjs/mod.rs:891-908、1532-1560）。
- `ViewObject` / `ScriptView`：视图对象与其 GPUI 实体；`ScriptView` 持有当前快照、上一代快照（防止「点击落在已被替换的帧上」）、主题键、失败信息（view.rs:35-90）。
- `RenderSnapshot`：不可变描述，内含 `SpecArena` 根、回调代际、指向 runtime 的 `Weak`（snapshot.rs:55-95）。
- `ShellRoot`：窗口级 overlay 宿主——dialog 栈、一个 sheet、toast 栈、焦点恢复、Tab 导航（root.rs:1-12、82-110）。
- `ScopePhase`：`Render` / `Event` / `Task` / `Layout` 四相；只有 `Event|Task` 允许 `notify`（scope.rs:37-62）。

### 2.3 引擎接缝

`engine/mod.rs` 明确列出了上层唯一可调用的形状（`load_app`、`instantiate_view_with_policy`、`build_snapshot`、`dispatch_click`……），并诚实说明这不是可替换引擎的契约，而是**依赖隔离层**：`ShellRuntime`/`ViewObject`/`ViewType` 就是 QuickJS 类型的重导出；没有 QuickJS 特性直接 `compile_error!`（engine/mod.rs:14-40、130-136）。对评估的意义：**今天只有 JavaScript（QuickJS）一条路**，不存在「换 Lua/Python」的选项，也没有 WASM。

### 2.4 调用作用域：四个阶段

脚本侧 `cx` 只携带「这是哪一次宿主调用」的代际号；`await` 之后旧 `cx` 失效并报 `StaleContext`，跨 `await` 必须用 `AsyncContext`（scope.rs:1-20；scheduler.rs:1-30；typings.rs:1003-1019、1142-1152）。

| 阶段 | 允许 | 禁止 | 依据 |
| --- | --- | --- | --- |
| `Render` | 读状态、注册回调、建元素 | `cx.notify()`、`cx.new()`、`InputState.new`、开 dialog、`set_theme` | scope.rs:58-62；typings.rs:1018-1025、1099-1111 |
| `Event` | 改状态、notify、spawn、IO | 复用已消费的 element | scope.rs:40-41 |
| `Task` | 同 `Event`，可跨 `await` | 同上 | scope.rs:42-43 |
| `Layout` | 只读、虚拟列表/ dock chrome | notify、创建 retained 状态、注册 handler | engine/mod.rs:100-115；dock_api.rs:1-40 |

这些限制不是风格问题：`DockArea.new` 在 `render` 里会抛错（dock_api.rs:85-117），`InputState.new` 同理（typings.rs:3205-3210）。移植 React 时最常见的错误就是把「组件内 `useState`」照搬成「render 里创建状态」。

### 2.5 渲染快照协议

```
状态变化 ──▶ build_snapshot(进入 VM 一次) ──▶ RenderSnapshot ──▶ 多个 GPUI 帧 materialize(不进 VM)
干净帧：dirty 的视图 render ─▶ 快照仍有效？──是──▶ materialize
                                  └──否──▶ script render() ─▶ 发布新快照 ─▶ materialize
```

- `build_snapshot` 是进入脚本 `render` 的**唯一**入口，且不在每帧调用；`metrics().script_renders()` 是计数器，基准测试 C 用它做回归门禁（engine/mod.rs:66-90；metrics.rs:7-67）。
- 只有一处例外：虚拟列表的行渲染器在 GPUI layout 阶段进入 VM（`render_virtual_items`），但它描述的是**可视窗口**而不是集合，并且跑在 `ScopePhase::Layout` 下（engine/mod.rs:92-115；snapshot.rs:20-50）。
- 快照持有回调代际，快照被丢弃即回调退休——这是同一个 runtime 上多个视图互不干扰的原因（snapshot.rs:15-30）。

### 2.6 失效与记忆化

`cx.notify()` 标记视图 dirty；`notify(entity)` 可定向到某个 retained 子视图（typings.rs:1011-1027）。`window.refresh()` 会重绘整个窗口（所有视图），源码注释明确警告「最容易误用、最贵」的调用（typings.rs:2505-2516）。**没有** `useMemo`/`memo` 等价物：`gpui.memo` 未构建（docs/gpui-shell.md:4524-4530）；模板缓存机制存在但未开放到脚本（docs/gpui-shell.md:4524-4535）。React 里靠 `useMemo` 省的 Markdown 解析，在这里应当靠「只在 `content` 变化时更新一个字段」实现。

### 2.7 热重载

`run --watch` / `dev` 监视源码并重建视图；`Watcher` 由宿主持有并可 `forget()`（watch.rs:1-20、296-410；host.rs:600-640 `dev` 语义）。重载保留策略、替换应用代际；**状态不跨重载保留**（docs/gpui-shell.md:4530-4535）。

---

## 3. 脚本 API 面

### 3.1 模块与全局

| 说明符 / 全局 | 内容 | 来源 |
| --- | --- | --- |
| `"gpui-kit"` | 原生元素与运行时新增（`div`、`svg`、`list`、`window` 相关类型、`Context`、`Task`…） | typings.rs:190-228 |
| `"gpui"` | `"gpui-kit"` 的兼容别名（`export *`） | typings.rs:228 |
| `"gpui-base"` | 布局助手、无样式组件、`Theme`、`InputState`、`TextView`、`DockArea` | typings.rs:229-235、2564-3780 |
| `"gpui-component"` | 有样式目录（默认 feature `components`） | component_registry.rs:213；components/mod.rs:31-70 |
| `"gpui-shell"` | shell 专有类型（Props、DialogOptions、ToastOptions、TaskOptions、ScopePhase…） | typings.rs:357-359 |
| `"gpui-fps"` | 性能 HUD | typings.rs:360、3798-3838 |
| `buffer/path/url/crypto/zlib` | LLRT 实现 | standard/mod.rs:52-80 |
| `fs/promises`、`process`、`os`、`net`、`websocket`、`console` | Shell 适配层（能力门控） | standard/mod.rs:28-50 |
| 全局 `window`、`localStorage`、`sessionStorage`、`fetch`、`TextEncoder/Decoder` | 浏览器式全局 | mod.rs:6854-6856、6861-6893；fetch.rs:16 |

**`window` 是真实全局**：dialog/sheet/toast、`paint_path`、测量与窗口控制都在它上面，且「每个调用都读取当前宿主调用，调用外抛错」（typings.rs:4150-4180；mod.rs:6844-6890）。

### 3.2 View 类

```js
import { View, div } from "gpui-kit";

export default class Notes extends View {
  init(_props, cx) { /* AsyncContext：创建状态/任务/定时器 */ }
  update(props) { /* 父视图 set_props 后 */ }
  render(cx) { return div().child("hi"); }
}
```

`init(props, cx)` 只跑一次，`cx` 是 `AsyncContext`；`render(cx)` 返回一个 element / Entity / string，在失效时运行而非每帧（typings.rs:1280-1305；mod.rs:6843-6870）。`init` 在最终 `ScriptView` 实体存在后才调用，这是任务归属能工作的前提（scheduler.rs:1-30；docs/gpui-shell.md:1614-1680）。注意：`View` 的构造函数会在 `super()` 里调用 `init`，所以**不要在类字段里初始化状态**（examples/js_todolist/main.js:38-45 的注释解释了这一点）。

### 3.3 状态与受控值

- `InputState.new({ placeholder?, value? })`；`value()`、`set_value(string | InputContent)`、`on("change" | "submit" | "focus" | "blur", handler)`、`set_masked/set_loading/set_step/set_min/set_max`、`release()`（typings.rs:3206-3250；mod.rs:6300-6322）。
- `TextareaState.new({ placeholder?, value?, rows? })`；另有 `set_rows`、`set_auto_grow(min,max)`、`set_soft_wrap`、`set_submit_on_enter`（typings.rs:3277-3315；mod.rs:6327-6352）。
- 受控组件：`Checkbox.new(id).checked(bool).on_change((checked, cx) => …)`、`Switch.new(id)`、`Radio/Toggle`（mod.rs:7054-7058；examples/js_todolist/ui.js:148-172）。
- `Input.new(state)`、`Textarea.new(state)`、`NumberInput.new(state)`（mod.rs:7173-7190）。
- 保留状态的创建时机是 `init` / 事件处理器，**不能是 `render`**（typings.rs:3200-3210）。

### 3.4 事件与回调

元素方法（全部返回同一个 element，可链式）：`on_click`、`on_hover`、`on_key_down`、`on_key_up`、`on_modifiers_changed`、`on_mouse_down`、`on_mouse_up`、`on_mouse_down_out`、`on_mouse_move`、`on_scroll_wheel`、`on_pinch`、`on_action`、`on_visible_range_change`、`key_context`、`track_focus`（typings.rs:1450-1630）。事件对象都有明确形状：`ClickEvent{click_count, modifiers}`、`KeyEvent{key, keystroke, modifiers, …}`、`MouseButtonEvent{button, position, local_position?, bounds?, modifiers}`（typings.rs:1155-1280）。

冒泡控制：`cx.stop_propagation()` / `cx.propagate()`（typings.rs:1036-1049）。`cx.phase()` 返回 `"render" | "event" | "task" | "layout"`（typings.rs:1050；scope.rs:48-57）。

### 3.5 元素与树

- `div()`、`h_flex()`、`v_flex()`、`svg(path)`、`image(path)`（typings.rs:2170-2195、2564-2568）。
- `.child(x)` / `.children(iterable)`：字符串是叶子元素；`Entity` 是保留子视图；一个 element 只能被消费一次（typings.rs:1349-1372）。
- `.when(cond, el => el.… )`：为真的分支必须返回元素（mod.rs:6280-6288）。
- `.map(el => …)`：把 element 交给函数并返回其结果（typings.rs:1347）。
- 嵌套深度上限 64（typings.rs:1352-1356；spec.rs:38 `MAX_DESCRIPTION_DEPTH`）。
- 元素描述一旦被父级消费即失效；不能存到实例字段里跨帧复用。

### 3.6 异步、任务与定时器

- 普通 `async`/`await` 可用；宿主在每个入口结束后排空 QuickJS job queue，否则 `await` 永不恢复（scheduler.rs:52-120）。
- `cx.spawn(body, opts?)`、`cx.sleep(ms)`、`cx.timer.after(ms, handler, opts?)`、`cx.timer.every(ms, handler, opts?)`；返回 `Task{cancel(), is_done()}`（typings.rs:1116-1128、4182-4212）。
- **没有** 全局 `setTimeout`/`setInterval`：它们是抛错桩，错误信息指向 `cx.timer`（sandbox.rs:226-247）。
- 任务归属：默认属于当前视图；`opts.owner: null` 才跨视图存活；取消 = 不再恢复（scheduler.rs:100-140；typings.rs:2143-2148）。
- 无顶层 `await`，无 Worker，脚本永不上后台线程（docs/gpui-shell.md:1677-1724）。
- 未捕获 rejection 经 `cx.spawn` 上报到 `tracing::error!`（scheduler.rs:129-135）。

### 3.7 动作与快捷键

```js
cx.bind_keys([{ keystroke: "cmd-s", action: "save" }, { keystroke: "cmd-n", action: "new-note" }]);
// 元素上：.key_context("Editor").on_action("save", (_e, cx) => this.save(cx))
```

`cx.bind_keys` 整批校验后才安装；`on_action(action, handler)` 接收 `ActionEvent{action}`；`window.dispatch_action(action)` 可从按钮触发同一动作（typings.rs:1029-1035、1238-1248、1540-1557、2446-2455）。有 keymap，但**没有**manifest 级 keybinding 贡献注册（docs/gpui-shell.md:4524-4545）。

### 3.8 样式与主题

- **无参样式**来自 GPUI 的 inspector 反射表：`flex_col`、`items_center`、`gap_2`、`rounded_md`、`text_sm`、`size_full`……源码注释称「数百个名字」；上游新增即自动出现，零维护（style.rs:1-30）。
- **有参样式**手工绑定，源码注释称「约四十个」：`.p()/.px()/.h()/.w()/.gap()/.bg()/.text_color()/.border()/.rounded()` 等（style.rs:14-24、422 `apply_param`）。
- 状态样式：`.hover(el => …)`、`.active()`、`.focus()`、`.group_hover(name, …)`（typings.rs:2039-2058）。
- 主题：`cx.theme()` 返回深度冻结的 token 快照，只在主题 revision 变化时重建；`cx.theme().colors.background` 等（mod.rs:6861-6893；typings.rs:1052、3775-3778）。切换主题用 `set_theme(...)`，只能在事件/任务里，不能在 render（theme_api.rs:102-150）。
- 默认调色板（light/dark）随 CLI 编译进二进制，token 名与 Web 侧常用命名高度一致：`background/foreground/surface/primary/secondary/muted/accent/destructive/border/input/ring`（crates/shell/src/default-tokens.json:1-45；theme_tokens.rs:121-141）。

### 3.9 Overlay：Dialog / Sheet / Toast

```js
window.open_dialog(() => v_flex().child("确定？"), { escape_dismissable: true }); // 返回栈深
window.close_dialog();
window.push_toast({ title: "已删除", level: "info", id: "cleared" }); // 返回 id
window.open_sheet_at("right", () => panel()); window.close_sheet();
```

Dialog 接收的是**返回元素的函数**而不是元素：对话框活过打开它的那次调用（typings.rs:2385-2420）。Toast 参数 `{title, description?, level?: "info"|"success"|"warning"|"error", timeout?, id?}`（typings.rs:2135-2141）。`ShellRoot` 负责多层叠加顺序与关闭顺序（root.rs:1-12、82-110）。`has_active_dialog()`/`has_active_sheet()` 在 render 里也可调用（typings.rs:2403、2415）。另有一条**组件式**路线：`"gpui-component"` 也导出 `Dialog/AlertDialog/Sheet/Notification` 组件，带 `.title()`、`.on_ok()`、`.on_cancel()`、`.on_close()`、`.placement()` 等方法（components/shell/window_effects/mod.rs:580-650）；自绘对话框用 `window.open_dialog`，需要现成外观时用组件。

### 3.10 Dock 与面板

这是 gpui-shell 目前最完整的产品化 UI 能力（examples/js_dock 可运行）：

```js
DockArea.register_panel("document", Document);          // 让保存的布局能重建
this.dock = DockArea.new("workspace", { version: 1 });
this.dock.add_panel(cx.new(Document, { caption: "main.js" }), { name: "document" });
this.dock.add_panel(cx.new(Files), { name: "files", placement: "left", size: 200 });
this.dock.on("layout_changed", () => this.dock.dump());  // 入 timer 去抖后存 localStorage
return dock_area(this.dock).flex_1()
  .tab_bar((group, cx) => …).empty_group((_, cx) => …)
  .drop_indicator((drop, cx) => …)
  .dock((dock, cx) => v_flex().child(dockBar(dock, cx)).child(dock_content().flex_1()));
```

- 完整方法：`add_panel`、`remove_panel`、`panels`、`dump`、`load`、`has_dock`、`is_dock_open`、`toggle_dock`、`remove_dock`、`dock_size`、`set_dock_size`、`set_dock_collapsible`、`is_locked`、`set_locked`、`is_zoomed`、`zoom_out`、`on("layout_changed")`、`release`（mod.rs:6578-6630；typings.rs:3603-3690）。
- `dock_area(...)` 的 chrome 只有**四个** hook：`tab_bar`、`empty_group`、`drop_indicator`、`dock`（mod.rs:6556-6560；typings.rs:3684-3702）。注意 typings 的文档句子写「六个 handler」，与声明不一致——以源码数组为准（见 §7.5 漂移）。
- chrome 里**不能注册事件处理器**（chrome 描述会被缓存、没有回调生命周期）；交互用「命令」：`.select_tab(group, i)`、`.close_panel(group, id)`、`.toggle_zoom(group)`、`.drag_tab(group, i)`、`.drop_tab(group, i?)`、`.toggle_dock(dock)`、`.resize_dock(dock)`（mod.rs:6520-6554；dock_api.rs:25-40）。
- 面板就是 View；可选 `serialize()`（保存布局时读，无宿主调用，不能碰 cx/entity）与 `deserialize(data)`（重建后调用）（examples/js_dock/main.js:44-54；typings.rs:3644-3675）。
- 所有编辑延迟到当前调用返回后生效，`panels()`/`dump()` 读的是本轮编辑前的状态（typings.rs:3589-3598）。
- 面板名有命名空间 `shell:<application>/<panel>`，两个应用同名不冲突（dock.rs:72-86）。

### 3.11 Standard Runtime（内置 Node 风格模块）

| 模块 | 导出 | 门控 |
| --- | --- | --- |
| `fs/promises` | `readFile writeFile readdir exists unlink rmdir mkdir stat lstat rename readlink` | `capabilities.fs.read/write` + 目录句柄（standard/fs.rs:6-18） |
| `process` | `run spawn exit nextTick platform arch`，以及 `process.env`、`process.dataDir` | `fs.execute`（run/spawn）、`process.exit`（exit）；env 白名单 | 
| `os` | `platform arch EOL homedir`（`homedir` 不需要授权） | 无 |
| `net` | `connect` | `network.hosts` |
| `websocket` | `connect` + 异步 `read/write/close` | `network.hosts` |
| `buffer/path/url/crypto/zlib/console` | LLRT 实现 | 无 |
| 全局 `fetch` | `{status, ok, url, text(), json(), arrayBuffer(), bytes()}` | scoped HTTP grant |

（standard/mod.rs:28-90；typings.rs:3885-4150；process.rs:34-48；sandbox.rs:268-345。）

---

## 4. 能力、策略与沙箱

### 4.1 默认拒绝

`Capabilities::default()` 是空集：没有文件、网络、存储、剪贴板、进程（capability.rs:26-65；lib.rs:188-199）。除 `sessionStorage` 外一切都要显式授予。

### 4.2 目录应用的默认授权（`run <dir>`）

CLI 的关键行为在 `host.rs`：先读同目录 `gpui-shell.json`，有就按 manifest 授权，没有就只给 `storage(true)`；两者都会**追加**「应用目录可读、存储目录可写」并授予 `exit`（host.rs:1168-1192、1062-1085）。也就是说：

| 能力 | 无 manifest 的 `run <dir>` | 有 manifest |
| --- | --- | --- |
| 读文件 | 应用目录 + 存储目录 | manifest 的 `fs.read` **加上**这两个 |
| 写文件 | 存储目录 | manifest 的 `fs.write` **加上**存储目录 |
| localStorage | 授予 | 默认授予，可写 `"storage": false` 关闭 |
| 网络 | **拒绝** | 按 `network.hosts` / `network.http` |
| 剪贴板 | **拒绝** | 按 `clipboard.read/write` |
| 进程 | **拒绝** | 按 `fs.execute` |
| 退出 | 授予 | 授予（`process.exit` 另有开关） |

这条对墨记是决定性的：**不给 manifest，`fetch` 一定失败**；必须写 `gpui-shell.json`。

### 4.3 给墨记的 manifest 示例

墨记的 API 是 `http://localhost:3001/api/notes`（README.md 的启动说明；src/lib/api.ts:9-10）。`HttpRequestGrant` 支持 scheme/host/port/method/path 五维精确授权，`port` 只在非默认端口时写（capability.rs:70-120；plugin.rs:738-760）。JSON 结构由 `CapabilitiesFile` 严格解析，未知字段直接拒绝（plugin.rs:715-780）。

```json
{
  "id": "com.moji.notes",
  "name": "墨记",
  "version": "1.0.0",
  "shell-version": "0.9.1",
  "entry": "main.js",
  "window": { "width": 1280, "height": 820 },
  "capabilities": {
    "fs": { "read": ["${homeDir}/Documents"], "write": ["${dataDir}"] },
    "network": {
      "http": [
        {
          "scheme": "http",
          "host": "127.0.0.1",
          "port": 3001,
          "methods": ["GET", "POST", "PATCH", "DELETE"],
          "path_prefixes": ["/api/notes", "/api/openapi.json"]
        }
      ]
    },
    "storage": true,
    "clipboard": { "read": true, "write": true },
    "process": { "exit": true }
  }
}
```

要点：`scheme` 默认 `https`，本地服务必须显式写 `"http"`；`port` 必须写 3001；`Authorization` 头允许携带（只禁 `host`、`content-length`、`connection` 等传输级头，standard/fetch.rs:157-171）；`Content-Type` 不会自动加，需脚本自己写。

### 4.4 `fetch` 的精确行为（决定 REST 客户端怎么写）

- 签名 `fetch(url, options?)`，`options` 只认 `method`、`headers`、`body` 三个键，其他键报类型错误（standard/fetch.rs:44-92）。
- body 只能是 string 或 `Uint8Array`；请求/响应各 8 MiB 上限，30 秒超时，最多 10 次重定向，且**每次重定向都重新授权**（standard/fetch.rs:11-13、196-204、244-290）。
- 返回对象：`status`、`ok`（200..300）、`url`、`text()`、`json()`、`arrayBuffer()`、`bytes()`（standard/fetch.rs:624-673）。**没有** `response.headers`、`Response` 构造器、`AbortController`、cookie jar、CORS。
- 未授权时报错文案直接给出修复方向：`HTTP request GET http://… is not granted; add it to capabilities.network.hosts or capabilities.network.http`（standard/fetch.rs:220-225）。

对墨记的含义：现有 `request<T>()` 封装（src/lib/api.ts:33-59）可以几乎逐行改写成脚本版，但 `ApiClientError` 里的 `response.status` 判 401 可用，`response.json()` 解析失败需要自己 try/catch（`json()` 在解析失败时 reject）。

### 4.5 存储

- `window.localStorage`（文件、跨重启）与 `window.sessionStorage`（内存），同时作为裸全局安装（mod.rs:6854-6856、6800-6830）。
- 值必须是字符串，`setItem` 会 `String()` 转换；读缺失返回 `null`（与 Web 一致）（mod.rs:6795-6818；typings.rs:3840-3884）。
- 写入是「缓存 + 后台线程落盘」，`setItem` 同步返回；需要确保落盘时 `await localStorage.flush()`（typings.rs:3876-3884；host.rs:712-790）。
- 上限：单文件 8 MiB、4096 键、单值 1 MiB、1024 个 flush 等待者（storage.rs:41-44）。
- 文件位置由宿主决定：`<data home>/gpui-shell/apps/<id>/store.json`，无 manifest 时按目录路径哈希（host.rs:1058-1085；lib.rs:224-252）。墨记的 token 存这里最合适：与浏览器里的 `localStorage.getItem("moji-api-token")` 语义相同（src/lib/api.ts:10）。

### 4.6 fs / process / clipboard / env / os

- `fs/promises` 全部走 `cap-std` 目录句柄，路径不可逃逸；`readFile` 返回文本/字节由调用决定，写单次 8 MiB（capability.rs:398-470；standard/fs.rs:6-18）。
- `process.run(command, args?, {cwd?, timeoutMs?})` 有界执行，父环境被清空（不是继承），`cwd` 必须在 `fs.read` 根内；`process.spawn` 流式版，view 释放/重载/关窗会杀掉整个进程组（process.rs:34-48；sandbox.rs:300-410；typings.rs:3938-4000）。
- 剪贴板：`cx.read_from_clipboard()` / `cx.write_to_clipboard(text)`，读写分别授权，拒绝文案指明缺哪一半（host.rs:1061-1092）。
- `process.env`：`default-env` 白名单（HOME/USER/LANG/TZ/PATH/EDITOR/DISPLAY/XDG…）+ `capabilities.process.env` 追加；`process.dataDir` 是应用数据目录（sandbox.rs:628-650；typings.rs:4010-4020）。
- `os.homedir()` 存在且不需要授权（standard/os.rs:7、29-42）——这条常被误以为没有，实际有。

### 4.7 策略归属：能力跟着代码走

`Policy` = 能力授予 + 设置文件（storage）+ host module 注册表；它**放在调用栈帧上**而不是线程/运行时上，因为 `await` 会跨时间，两个插件可能在一个 runtime 里交替运行（policy.rs:1-60）。视图在加载时**冻结**自己的能力授予，之后改默认值不会影响已加载代码（policy.rs:271-310）。多应用宿主应为每个应用建独立 `Policy`（policy.rs:194-215）。对混合架构的意义：如果墨记同时挂第三方插件，插件拿不到墨记的能力。

### 4.8 沙箱与资源上限

- 冻结 `Object/Array/Function/String/Number.prototype`（可由宿主关闭）（sandbox.rs:200-218）。
- `eval`/`Function` 构造器在非开发模式下被替换为抛错版本；`--dev` 才放开（sandbox.rs:169-200、204-218；host.rs:600-640）。
- 缺席全局有具名桩：`setTimeout`、`setInterval`、`clearTimeout`、`clearInterval`、`require`（sandbox.rs:226-247）。
- 中断预算：render/layout 2s、event/task 5s、模块求值 10s；栈上限 1 MiB（sandbox.rs:735-780、747；mod.rs:1702-1703）。
- 内存上限存在（测试里设置 16 MiB 观察 OOM 文案）（sandbox.rs:1227）。
- 模块解析限定应用根，静态与动态 `import()` 都受限（sandbox.rs:18-30）。

---

## 5. 快速上手与示例剖析

### 5.1 最小流程

```bash
cd /home/andy/work/github/gpui-kit
cargo run -p gpui-shell -- run examples/js_todolist
cargo run -p gpui-shell -- check examples/js_todolist   # 无窗口校验
cargo run -p gpui-shell -- types examples/js_todolist   # 生成 gpui-kit.d.ts
```

`run` 解析目录（也接受直接指向 `main.js` 或父目录），加载入口模块、取默认导出的 View 类、挂载为窗口根视图（README.md:75-100；runtime.rs:137-179；host.rs:35）。

### 5.2 CLI 子命令

`run`、`dev`（= `run --watch --dev`）、`new`、`check`、`types`、`list`、`agents`、`bundle`（host.rs:399-410、600-706）。`check` 的边界必须说清：它加载应用、构建描述、在隐藏窗口里物化「急切的原生元素」，**不检查布局、绘制、延迟槽、嵌套视图渲染、后续交互与异步状态**（host.rs:684-688）。所以 `check` 通过 ≠ 应用正确。

### 5.3 `examples/js_todolist` 结构

| 文件 | 作用 | 关键行 |
| --- | --- | --- |
| `main.js` | 主视图：输入、过滤、增删、清空、渲染 | 39 类、47 InputState、52 `load()`、114 `open_dialog`、118 `push_toast`、128 `render` |
| `storage.js` | 能力门控存储 + JSON 编解码 + 降级为内存 | 3-6、17-31、33-39 |
| `confirm.js` | 返回元素函数的确认对话框 | 16-40 |
| `ui.js` | 表现层：SPACE 尺度、label/muted/title、button/iconButton/field/checkbox、icon | 17、22-48、69-186 |
| `icons/*.svg` | 应用自有图标；`svg("icons/x.svg")` 相对应用根 | ui.js:48-49 |
| `jsconfig.json` | 编辑器配置（checkJs、strict、strictNullChecks:false 及原因） | 1-31 |
| `types.d.ts` | 手写业务类型（Todo/Filter/Variant…） | 1-28 |

值得注意的模式：`commit()` 统一保存 + `cx.notify()`（main.js:73-76）；清空完成项时用 `window.open_dialog(confirmClear(count, cx, onConfirm))`，确认后 toast（main.js:106-125）；存储失败降级为「本次运行内存中」并在 footer 说明（storage.js:3-8；main.js:248-260）。这些模式可以直接搬到墨记。

### 5.4 `examples/js_dock` 结构

`main.js` 定义三种 View（Document/Files/Outline），`init`（117 行起）里注册面板、建 `DockArea`、`load` 保存的布局或默认布局、监听 `layout_changed` 并 500ms 去抖写 `localStorage`（main.js:121-152）；`render`（156 行起）用 `dock_area` + 四个 chrome hook，把面板内容放在 `dock_content()` 处（main.js:173-210）；`ui.js` 是 chrome 表现层（tab 的 `select_tab`/`drag_tab`/`close_panel`、dock 的 `toggle_dock`/`resize_dock`）（ui.js:1-159）。这是墨记「侧边栏 + 编辑/预览分栏」最接近的现成范式。

---

## 6. 在 Rust 宿主中嵌入 / 纯脚本整应用

### 6.1 两种运行形态

1. **纯脚本整应用（最快）**：直接 `gpui-shell run ./moji`；应用目录提供 `main.js` + `gpui-shell.json`；发布用 `bundle`（macOS .app / Linux tar.gz / Windows zip；不携带 runtime，依赖已安装的 `gpui-shell` 或下载它，见 host.rs:687-706）。注意：`bundle` 只是打包，**运行时仍需系统里有 gpui-shell**，这一点源码注释写得很直白。
2. **Rust 宿主嵌入（产品级）**：自己写 `main.rs`，用 `gpui-shell` 作库，脚本只画 UI；需要原生能力时加 `HostModule`。

### 6.2 嵌入代码骨架

```rust
gpui_shell::init(cx);                                  // 或 init_with_components(cx, &catalog)
let runtime = gpui_shell::ShellRuntime::new(cx)?;      // 一个 VM，装为该 App 默认
cx.open_window(options, move |window, cx| {
    let root = runtime.load(&app_root, window, cx);    // 失败会渲染可选择的错误界面
    #[cfg(debug_assertions)]
    if let Ok(watch) = runtime.watch(&root, window, cx) { watch.forget(); }
    root                                               // Entity<ShellRoot>
})?;
```

（lib.rs:294-310；engine/quickjs/mod.rs:1576-1628；plugin.rs:1471-1545；watch.rs:410；docs 有同一段骨架 website/shell/hosting.md:17-45。）

关键 API：`load`（失败也返回可交互的错误根）、`try_load`（结构化错误）、`check`（无窗口校验，返回描述文本）、`set_editor_files(false)`（打包应用不写编辑器文件）、`write_type_declarations(root)`、`read_metrics()`（plugin.rs:1471-1545；engine/quickjs/mod.rs:1984-2075）。

### 6.3 给脚本补原生能力：HostModule

Rust 侧注册、脚本侧按名 import；参数与返回值只能是 `HostValue`（null/bool/number/string/array/object），宿主函数不得重入引擎（host_modules.rs:1-110）：

```rust
gpui_shell::export_module(
    HostModule::new("moji")
        .function("pick_markdown_file", |_| Ok(HostValue::from("/tmp/a.md")))      // 同步
        .async_function("search_notes", |args| async move { … })                   // 返回 Promise
        .declarations("export function pick_markdown_file(): string | null;"),
)?;
// 脚本: import { pick_markdown_file } from "moji";
```

`export_module` 拒绝运行时保留名（`gpui-kit`/`path`/`process`…），注册必须在加载应用之前；撤销用 `clear_exported_modules()`（lib.rs:450-465；host_modules.rs:750-790；HostModule 构建见 host_modules.rs:413-650）。这是给墨记补「文件对话框」「SQLite 查询」的官方通道，也是唯一通道（脚本不能 dlopen 原生扩展）。

### 6.4 自定义组件目录

如果要把墨记特有的控件（比如笔记卡片）做成脚本可 import 的组件，需要 Rust 侧 `ComponentRegistry::register(ComponentDescriptor::new(...).with_constructors(...).with_methods(...))`、`register_state(StateDescriptor::new(...))`，再 `freeze()`；目录有自己的模块名（`DEFAULT_COMPONENT_MODULE` 默认 `"gpui-component"`）（component_registry.rs:206-213、1793-1830、2092-2270；components/mod.rs:31-70）。这一步不是必需的：用 `div()` 组合即可，只有「需要原生状态/原生行为」时才值得注册。

---

## 7. 类型声明生成与覆盖

### 7.1 生成物

- `gpui-kit.d.ts`（固定文件名，编辑器按「在项目里」发现它）+ `jsconfig.json`（仅当目录没有任何配置时才写）（typings.rs:99-105、119-166）。
- 输出确定性（无时间戳、无反射顺序），升级 runtime 后是可审阅的 diff（typings.rs:170-183）。
- 触发方式：`run`/`check`/`dev` 每次启动自动刷新（`set_editor_files(true)`），`types` 显式生成；`--packaged` 不写（host.rs:60-88、797-820；engine/quickjs/mod.rs:1988-2002）。

### 7.2 声明从哪来（为什么可信）

- 无参样式来自 `style::known_names()`——与 JS 预编译原型**同一张表**；有参样式的参数类型由 `style::apply_param` **探测**得出，不是第二份手写表（typings.rs:36-52）。
- 颜色 token 联合类型来自 gpui-base 的语义字段名；`ScopePhase` 联合来自枚举本身（typings.rs:52-56）。
- 组件来自 `FrozenComponentRegistry` 的描述符：每个组件 `ConstructorDescriptor`/`MethodDescriptor` 决定 `export const X` 与其方法；状态来自 `StateDescriptor`（typings.rs:236-360；component_registry.rs:221-260）。
- Host 注册的模块也会生成 `declare module "<name>"`，有 `declarations()` 就原样输出，没有就退化为 `(...args:any[]) => any`（typings.rs:60-78、436-520）。

### 7.3 明确不覆盖的内容

类型系统管不到：能力是否被授予（同一句 `fetch` 总能通过类型检查）、元素生命周期（复用已消费元素仍能通过类型检查、运行时报错）、方法是否适用于该组件（所有元素共享一个 `NativeElement` 原型，`.checked(true)` 在 `div` 上合法但无效）、retained entity（typings.rs:62-90）。`strictNullChecks:false` 是运行时形状决定的，不是偏好（examples/js_todolist/jsconfig.json:3-31）。

### 7.4 组件目录覆盖

两层要分开看。

- **`gpui-base` 组件面**（引擎 prelude 直接绑定，`gpui-kit.d.ts` 的 `BASE` 块**静态**声明）：`Button/Link/Checkbox/Switch/TextView/Tabs/Tab/Progress/Avatar/Pagination/Accordion/CalendarState/Radio/Toggle/RadioGroup/ToggleGroup/Table/TableRow/TableHead/TableCell/h_resizable/v_resizable/resizable_panel/Collapsible/Popover/HoverCard/Popup/Select/Combobox/DatePicker/Scrollbar/v_virtual_list/h_virtual_list/InputState/Input/NumberInput/TextareaState/Textarea/SliderState/OtpState` 等（typings.rs:2564-3780；examples/js_todolist/ui.js:13 就是从 `gpui-base` import `Button/Checkbox/Input` 的）。
- **`gpui-component` 目录**（默认 feature；声明由注册表在运行时生成）：`crates/shell/src/components/shell` 共注册 **87 个组件名**，例如 `Accordion/AccordionItem/Alert/Attachment/Avatar/Badge/Breadcrumb/Bubble/Button/Clipboard/…/Command/DropdownButton/DropdownMenu/Editor/Field/Form/GroupBox/HoverCard/Icon/Image/Kbd/Label/Link/List/Marker/Menu/MenuBar/Message/Pagination/Popover/Progress/Questionnaire/Radio/RadioGroup/Rating/Resizable/Scroll/Scrollbar/Select/Separator/Settings/ShimmerText/Sidebar/…/Skeleton/Spinner/StatusBar/Stepper/Tab/TabBar/Table/Tag/Text/Textarea/TitleBar/Toolbar/Tooltip/Tree/TreeItem/WebView`（`grep ComponentDescriptor::new` 的并集；分组注册见 components/shell/mod.rs:5-33）。
- `component-inventory.json` 的 157 条目 / 139 registered / 158 导出名是 **ui+story+webview 三来源的合并统计**，不等于某个模块的 API 清单；以 `types` 命令生成到项目里的 `.d.ts` 为准。

### 7.5 如何确认「到底绑定了什么」

三处交叉核对，别只信文档：

1. `cargo run -p gpui-shell -- types <dir>` 生成当前 runtime 的真实声明（最权威，因为与运行的是同一个进程）。
2. `component-inventory.json` + `ComponentRegistry::descriptors()`（component_registry.rs:2463-2475）。
3. 源码表：`style.rs` 的 `known_names()`、`engine/quickjs/mod.rs` 的模块导出表（mod.rs:1115-1215 的 `exports` 模块列了 `GPUI`/`GPUI_BASE`/`GPUI_COMPONENT`/`GPUI_FPS` 的导出名）。

**已知的文档漂移（必须按源码）**：`docs/gpui-shell.md` §26 说 dock「在 Rust 里完整、没有引擎绑定」、说 host module 通过 `native(name)` 访问、说 `gpui-component` 绑定注册表未构建——这三条都与源码不符：dock 有完整 JS 面（dock_api.rs、examples/js_dock）、host module 是 `import` 而非 `native()`（host_modules.rs:1-60）、`components` 是默认 feature，shell 目录注册了 87 个组件名（Cargo.toml:30-34；components/shell/mod.rs:5-33）。另外 `dock_area` 的文档句子写「六个 handler」，实际只有四个（§3.10）。

---

## 8. 墨记（notes）桌面版可行性

### 8.1 逐功能映射

| 墨记功能（现状） | 在 gpui-shell 上 | 结论 |
| --- | --- | --- |
| 应用外壳/侧栏/工作区/状态栏（src/App.tsx:131-231） | `v_flex/h_flex` + 布局方法链 | **1:1 可做**，但 CSS 要重写 |
| 笔记列表 + 搜索 + 置顶排序（src/components/Sidebar.tsx；src/hooks/useNotes.ts:7-13） | `InputState` + `cx.timer.after` 去抖 + 列表映射；长列表用 `v_virtual_list`/`list` | 可做 |
| 自动保存（保存状态机、去抖、串行化）（useNotes.ts:58-96） | 普通字段 + `cx.timer.after` + `cx.spawn`；`Task` 取消 | 可做，逻辑需手写 |
| 编辑器（src/components/Editor.tsx） | `TextareaState` + `Textarea`（`set_auto_grow`/`set_soft_wrap`）；`Editor` 组件无脚本取值/赋值，不适合受控编辑（media/editor.rs:53-120） | 可做 |
| Markdown 预览（src/components/Preview.tsx；src/lib/markdown.ts） | `TextView.markdown(id, text)` + `.scrollable(true)`（typings.rs:2577-2587） | **可做，但渲染器不同**：无 `marked` 的 GFM/breaks 选项、HTML 不支持（typings.rs:2577） |
| 预览内图片 | TextView 按策略 GET 加载图片，需相应 `network.http` GET 授权（materialize/text_view.rs:188-206） | 需授权；本地 file 图片不行 |
| 工具栏：视图模式/保存态/置顶/刷新（src/components/Toolbar.tsx） | 自绘按钮 + `Button.new` 或 `div().on_click`；分栏用 `h_resizable`/`resizable_panel` | 可做 |
| 确认删除对话框（src/components/ConfirmDialog.tsx） | `window.open_dialog(() => …)` + `window.close_dialog()` | **1:1 可做** |
| 错误横幅（App.tsx:162-170） | 条件渲染一个 `div()`（带 `role`/颜色）+ 关闭按钮；或直接 `push_toast({level:"error"})` | 可做 |
| Toast 通知 | `window.push_toast(...)` | 1:1 |
| Token 输入弹窗 + 401 重试（src/components/ApiDialog.tsx；api.ts:24-31） | `window.open_dialog` / `open_sheet`；token 存 `localStorage` | 可做 |
| REST 调用（src/lib/api.ts:33-92） | `fetch` + manifest scoped HTTP grant + `cx.spawn` | **可做（必须 manifest）** |
| 快捷键 Cmd/Ctrl+S、N（App.tsx:61-72） | `cx.bind_keys` + `on_action`，或 `on_key_down` | 可做 |
| 窄窗口响应式（App.tsx:41） | `window.viewport_size()` 在 render 里读（typings.rs:2464-2467） | 可做 |
| 图标（lucide-react） | `svg("icons/*.svg")` 从应用目录取；需导出/改写图标资源 | 需搬运资源 |
| Markdown 导入（文件选择 + `file.text()`，App.tsx:80-94） | **无文件对话框**；只能：手输路径 + `fs/promises.readFile`（需 `fs.read` 根），或 Rust HostModule 提供对话框 | **必须 Rust 或降级交互** |
| 导出 `.md` 下载（App.tsx:96-109） | **无「另存为」**；可写 `fs.writeFile` 到已授权目录 | **必须 Rust 或固定目录** |
| 服务端/SQLite（server/db.ts、server/index.ts） | 无 DB 绑定；继续用 Node 服务，或把数据层搬进 Rust HostModule | **留在 Rust/Node** |
| 系统菜单/托盘/多窗口 | 不支持（§26；源码无） | **不做** |

### 8.2 三类结论

- **1:1 或接近 1:1**：Dialog/Toast/主题 token/`localStorage`/`fetch`/`View`+`cx.notify()`/工具栏按钮/列表渲染/快捷键。
- **可做但要重写**：全部样式与布局（CSS→方法链）、React 状态与副作用（hooks→字段+`notify`+timer+spawn）、Markdown 渲染（marked+DOMPurify→`TextView.markdown`）、图标资源、响应式。
- **必须留在 Rust（或继续用 Node 服务端）**：系统文件对话框（导入/导出）、SQLite、原生菜单/托盘、多窗口、进程内拖放、大规模全文检索（若不在服务端做）。

### 8.3 推荐架构 A：纯脚本 App + 现有 Node API（最快落地）

```
gpui-shell (已安装的二进制)
  └─ moji/                      ← 新增，脚本应用目录
       main.js  ui.js  api.js  store.js
       gpui-shell.json          ← 网络/存储/剪贴板授权
       icons/*.svg
  └─ 现有 Express + SQLite（继续跑在 :3001）
```

- 启动：`gpui-shell run ./moji`；开发：`gpui-shell dev ./moji`。
- 优点：1–2 天可跑通主流程；不改现有服务端；`localStorage` 迁移 token。
- 缺点：桌面应用仍依赖一个 Node 进程；无文件对话框（导入只能「路径输入 + 读已授权目录」）；发布 `bundle` 仍要求目标机器有 gpui-shell（host.rs:687-706）。
- 适合：验证「原生窗口 + 原生输入」体验是否值得，以及作为 Rust 宿主方案的 UI 原型。

### 8.4 推荐架构 B：Rust 宿主 + HostModule（产品级）

```
moji-desktop (Rust, 自己的 bin)
  ├─ gpui_shell::init_with_components(...) + ShellRuntime::new_with_components(...)
  ├─ Capabilities: fs.read/write 数据目录, clipboard, storage, network.http 仅 localhost:3001
  ├─ HostModule("moji"):
  │    pick_import_file() -> string | null     // 原生文件对话框
  │    save_export_file(name, content) -> string | null
  │    notes_query(sql|params) / notes_upsert(...)  // 直接走 rusqlite
  │    set_token / get_token                   // 或继续用 localStorage
  └─ 脚本 UI（= 架构 A 的 main.js/ui.js，把 api.js 换成 host 调用或保留 fetch）
```

- 优点：单二进制、无 Node 依赖、导入导出原生、数据本地；能力最小化（脚本只有 UI 逻辑）。
- 成本：Rust 侧要写 ~300–600 行（宿主骨架 + HostModule + SQLite schema + 文件对话框），并维护两套类型声明（`HostModule::declarations` 可让 `.d.ts` 自动生成，见 §7.2）。
- 何时选 B：如果要发布给非技术用户、要离线、要系统菜单/文件关联。

### 8.5 风险与未确认项（诚实清单）

1. **M0/预览级成熟度**：接口可能在小版本间变化，README 与 docs 都明说实验性（README.md:30-36；docs/gpui-shell.md:3-6）。
2. **文档漂移**：§26 已落后于源码（dock、host module 调用方式、component 目录）；本文件以源码为准，其余章节引用 docs 时请复核。
3. **Markdown 渲染差异**：`TextView` 的 Markdown 是原生渲染，不支持 HTML/CSS（typings.rs:2577），GFM 表格/任务列表/`breaks` 行为**未在源码中声明为可配置**——需要实际跑起来逐项对比（本报告未编译/未运行，属未确认项）。
4. **中文输入法（IME）**：源码有文本编辑层（gpui-base），但**未验证**中文 IME 候选窗与组合输入在目标平台的表现；这是桌面中文笔记应用的阻断级风险，必须实机验证。
5. **不存在的能力**（源码 grep 确认）：系统文件对话框、SQLite、原生菜单、托盘、多窗口（`gpui.open_window`）、拖放绑定（`on_drag`/`on_drop`）、`native()` 全局。另：`Editor` 组件虽已注册，但 `EditorState` 没有脚本侧取值/赋值方法，语言只支持 `rust`/`json`，不能当 Markdown 受控编辑器用（components/shell/media/editor.rs:53-120）。
6. **`fetch` 无 headers 读取**：无法读 `Content-Type`/`Retry-After` 等；墨记目前只用到 `status` 与 `response.json()`（src/lib/api.ts:46-58），所以不构成阻断。
7. **能力提示/授权 UI 未构建**：manifest 的 `capabilities` 是「请求」，但「向用户展示并批准」的模型还没有（docs/gpui-shell.md:4524-4545）；嵌入宿主需自己做。
8. **无自动依赖追踪**：每个状态变化都要显式 `cx.notify()`；漏掉就是「点了没反应」，且没有 DevTools（docs/gpui-shell.md:4544-4547 明确未构建）。
9. **`bundle` 不内嵌 runtime**：发布链路需要目标机预装 gpui-shell 或联网下载（host.rs:687-706）。
10. **图标/字体资源**：`svg()` 只能从应用目录取且缺资源只警告不报错（docs/gpui-shell.md:4414-4423），图标漏拷会「静默不显示」。

### 8.6 最终判定

- **「用 JS 重写墨记的全部 UI」——可以，今天就能跑**，但成果是一个 GPUI 原生窗口应用，不是网页；CSS 与 React 生态全部要换掉。
- **「不改后端、纯脚本做桌面版」——可以（架构 A）**，代价是继续依赖 Node 服务、且导入/导出退化。
- **「单二进制、可发布的桌面产品」——需要 Rust 宿主（架构 B）**，文件对话框与 SQLite 是必须补的两块，补法有官方通道（`HostModule`）。
- 因此答案不是 yes/no，而是 **partly**：UI 层 yes，系统集成层 no（今天），中间用 Rust 补齐。

---

## 9. 附：关键源码索引

| 主题 | 位置 |
| --- | --- |
| 目标/非目标/M0 | crates/shell/README.md:6-36 |
| 架构总览（权威长文） | docs/gpui-shell.md:36-125、376-745 |
| 引擎接缝契约 | crates/shell/src/engine/mod.rs:14-136 |
| 渲染快照协议 | crates/shell/src/snapshot.rs:1-95；view.rs:1-90 |
| 调用作用域四阶段 | crates/shell/src/scope.rs:37-90 |
| 能力类型 | crates/shell/src/capability.rs:30-400 |
| 策略归属 | crates/shell/src/policy.rs:1-310 |
| 目录应用授权 | crates/shell/src/host.rs:1058-1192 |
| manifest 结构 | crates/shell/src/plugin.rs:62-120、689-780 |
| fetch 实现 | crates/shell/src/engine/quickjs/standard/fetch.rs:11-290、624-673 |
| 存储实现 | crates/shell/src/storage.rs:41-44；engine/quickjs/host.rs:797-958 |
| 沙箱 | crates/shell/src/engine/quickjs/sandbox.rs:169-247、735-790 |
| Dock（引擎无关半） | crates/shell/src/dock.rs:1-120、219-520 |
| Dock（JS 面） | crates/shell/src/engine/quickjs/dock_api.rs:1-70；mod.rs:6520-6630 |
| 组件注册表 | crates/shell/src/component_registry.rs:206-260、1793-2270 |
| 类型声明生成 | crates/shell/src/typings.rs:99-183、436-560、638-680 |
| 整应用加载/校验 | crates/shell/src/plugin.rs:1471-1545 |
| CLI 解析与帮助 | crates/shell/src/host.rs:399-484、600-706 |
| JS prelude（全局与 cx） | crates/shell/src/engine/quickjs/mod.rs:5711、6780-6960 |
| 示例：todolist | examples/js_todolist/{main,ui,storage,confirm}.js |
| 示例：dock | examples/js_dock/{main,ui}.js |