# 01 · gpui-kit 架构与核心 API

> 面向从 **React / TypeScript** 转向 Rust 桌面开发的读者。这是「墨记」桌面化分析的第 1 篇：
> 讲清仓库分层、GPUI 编程模型、基础层（gpui-base）能力、启动骨架与版本策略；
> 组件选型、Shell 运行时、应用范式、迁移计划见同目录其余文档。

**分析对象与引用约定**

- 仓库 `/home/andy/work/github/gpui-kit`，工作区版本 `0.9.1`，快照 commit `6f7f4d96`（2026-11-13 读取）。
- `crates/…:行号`、`docs/…`、`website/…` 指 gpui-kit；`notes/src/…:行号` 指墨记仓库。行号以该快照为准。
- 结论来自源码、仓库自带文档与示例。**编译验证已完成**：仓库 `hello_world` 示例
  `cargo check --locked --offline -p hello_world` 通过（exit 0）；与 §8 骨架同构的 `notes/desktop` 已
  `cargo check` / `cargo build` 通过（exit 0、0 warning、137 MB ELF，ldd 无缺失），本文引用的 gpui-kit API
  都被该构建实际编译过；完整命令与产物见 `desktop/BUILD-LOG.md`。
- GPUI 本体是 `gpui-pre-*` 0.3.12 快照，源码不在本仓库；涉及 GPUI 核心语义时引用仓库内**使用**这些 API
  的真实代码，以及第一方文档 `website/docs/*.md`。

## 0. TL;DR
| # | 结论 | 依据 |
|---|------|------|
| 1 | 应用只依赖 **一个** crate：`gpui-kit`，它带入 GPUI + base + component + 图标 | `README.md:22-31`、`crates/kit/src/lib.rs:5-14` |
| 2 | 分层为 **GPUI → gpui-base（行为）→ gpui-component（样式）**，依赖只向下 | `docs/ARCHITECTURE.md:34-55`、`README.md:52-106` |
| 3 | 没有虚拟 DOM：`Entity` 跨帧持状态，`render` 每帧返回**一次性** element 树 | `website/docs/render.md:9-11` |
| 4 | 没有 hooks：状态＝结构体字段，变更＝`cx.notify()`，共享＝`Entity` / `Global` | `website/docs/entity.md:11-17`、`examples/ai_recipes/src/settings.rs:15-44` |
| 5 | 快捷键＝`Action` + `cx.bind_keys` + 聚焦路径上的 `.on_action`，不是 `addEventListener` | `crates/kit/src/lib.rs:52-81`、`website/docs/action.md:42-90` |
| 6 | 样式＝`Styled` 链式方法，命名对应 Tailwind（`flex items-center gap-2` → `.flex().items_center().gap_2()`） | `website/docs/style.md:9` |
| 7 | 开箱：75+ 组件、Lucide 图标、21 套主题 JSON、markdown/编辑器、dock、UI 测试、WASM | `README.md:16-18`、`crates/component/src/lib.rs:29-97` |
| 8 | **不**开箱（框架封装层）：HTTP 客户端、数据库/本地存储、自动更新——墨记需自带；文件对话框则由 GPUI 核心 `App::prompt_for_paths` 原生提供（§3.4/§10） | `crates/base/src/lib.rs:12-91`（无 http/storage）、`examples/markdown/src/main.rs:1380`（系统文件对话框用法） |

## 1. 分层：一个依赖，四层可寻址
### 1.1 工作区 crate 一览
| crate（包名） | 路径 | 角色 | 关键依赖 | 发布 |
|---|---|---|---|---|
| `gpui-kit` | `crates/kit` | **门面**：唯一依赖，re-export 各层 | gpui、gpui-base（总是）、gpui-component（`component`）、gpui-kit-assets（`assets`） | 是（`crates/kit/Cargo.toml:1-14,78-93`） |
| `gpui-base` | `crates/base` | 无样式**行为/状态/基础设施** | gpui；不依赖 component | 是（`crates/base/Cargo.toml:1-14`） |
| `gpui-component` | `crates/component` | **样式化**组件库（60+ 模块） | gpui、gpui-base、gpui-kit-assets | 是（`crates/component/Cargo.toml:1-16`） |
| `gpui-kit-assets` | `crates/assets` | Lucide 图标 / `AssetSource` | 仅 gpui | 是（`crates/assets/Cargo.toml:1-14`） |
| `gpui-fps` | `crates/fps` | FPS/帧耗时/CPU/GPU HUD | gpui（`profiler`）、sysinfo | 是（`crates/fps/Cargo.toml:1-14`） |
| `gpui-webview` | `crates/webview` | 嵌入式 WebView（wry） | gpui-kit（`default-features=false`）、wry | 是（`crates/webview/Cargo.toml:11-29`） |
| `gpui-shell` | `crates/shell` | JS/TS 脚本运行时（QuickJS） | gpui-base（可选 component/webview） | 是（`crates/shell/Cargo.toml:1-13`） |
| `gpui-component-story` | `crates/story` | 组件画廊 / 参考应用 | gpui-kit（含 `speech`）、gpui-fps | 否（`crates/story/Cargo.toml:1-6`） |
| `gpui-component-story-web` | `crates/story-web` | 画廊的 WASM 入口（cdylib） | gpui-kit、story | 否（`crates/story-web/Cargo.toml:1-15`） |

### 1.2 依赖方向
```text
应用（墨记 desktop）── 只依赖 gpui-kit（门面 / 版本对齐 / init / open_window）
        ├── gpui-component（样式层）──┐
        ├── gpui-base（行为层）───────┼── GPUI（gpui-pre-* 0.3.12 + 平台后端）
        ├── gpui-kit-assets（图标）───┘
        └── gpui-fps / gpui-webview / gpui-shell（可选横向能力）
```

规则由 base 架构文档写明：依赖只向下，`gpui-base` **不得**导入 component 的主题或资源；
component 的 init 可以初始化 base 主题，但 base 必须能单独初始化（`docs/ARCHITECTURE.md:49-51`、
`crates/base/README.md:23`）。

### 1.3 `use gpui_kit::*` 导入了什么
`crates/kit/src/lib.rs:5-17` 的模块文档表是权威答案：

| 路径 | 实际 crate | 条件 | 说明 |
|---|---|---|---|
| `gpui_kit::*` | `gpui`（或 gpui-fast） | 总是 | **GPUI 本体**：`div`、`Entity`、`Context`、`Render`、`Window`、`Action`、`KeyBinding`、`Styled`… |
| `gpui_kit::platform` | `gpui_platform` / `gpui_fast_platform` | 非 iOS/Android | `application()`、`linux(...)` 等 |
| `gpui_kit::web` | `gpui_web` / `gpui_fast_web` | `wasm32` | `WebPlatform` 等 |
| `gpui_kit::base` | `gpui-base` | 总是 | 无样式行为层 |
| `gpui_kit::component` | `gpui-component` | `component`（默认开） | 样式化组件 |
| `gpui_kit::assets` | `gpui-kit-assets` | `assets`（默认开） | 默认 Lucide 图标 |
| `gpui_kit::test` | `crates/kit/src/test.rs` | `test-support` | UI 集成测试工具 |

对应源码：`pub use ::gpui::*`（`crates/kit/src/lib.rs:100-103`）、`base`（`:130`）、`component`（`:169-170`）、
`assets`（`:172-173`）、`platform`（`:138-142`）、`test` 模块（`:127-128`）。
`#[doc(hidden)] pub use crate as gpui;`（`:116-117`）让 `gpui::…` 宏路径继续可用。门面 re-export 有编译期契约测试：
`crates/kit/tests/integration/exports.rs:9-43` 验证"只 `use gpui_kit::*;` 就能用 `Div`/`Window`/`actions!` 等"，
`:66-72` 验证 `application`/`init`/`base` 总是存在。

### 1.4 feature 开关
`crates/kit/Cargo.toml:17-76`：

| feature | 默认 | 作用 |
|---|---|---|
| `component` | ✅ | 引入 `gpui-component`，`gpui_kit::component` 可用 |
| `assets` | ✅ | 默认图标 `gpui_kit::assets` |
| `gpui-fast` | ❌ | 用 GPUI Fast 替换内核/平台/Web 与所有已启用层（导入不变） |
| `test-support` | ❌ | GPUI 测试 harness + `gpui_kit::test` 工具 |
| `profiler` / `inspector` | ❌ | 帧插桩 / 调试检查器与反射表 |
| `decimal` | ❌ | 精确小数输入（金额类） |
| `speech` | ❌ | 麦克风 + 系统语音识别（`crates/component/Cargo.toml:29-43`） |
| `tree-sitter` / `tree-sitter-<lang>` | ❌ | 语法树高亮 + 折叠 + 语法感知编辑（`crates/component/Cargo.toml:22,46+`） |
| `syntect` | ❌ | 轻量高亮（约 200 语言，无语法树；与 tree-sitter 同开时用后者）（`crates/component/Cargo.toml:23-28`） |

**墨记建议**：默认 feature 即可；markdown 代码块要彩色高亮时加 `syntect`（体积小、WASM 友好）。

### 1.5 `gpui_kit::init(cx)` 的调用链
```text
gpui_kit::init(cx)                    // crates/kit/src/lib.rs:207-212
└─ gpui_component::init(cx)           // crates/component/src/lib.rs:131-152
   ├─ theme::init / global_state / root / input / diff / dock / sheet / list /
   │  command / notification / popover / menu / table / tooltip …
   └─ gpui_base::init(cx)             // crates/component/src/lib.rs:137
      └─ Theme 全局、GlobalState、reduced-motion、layout-direction、
         dialog/focus_trap/popover/sheet/combobox/color_picker/select/
         number_input/time_field/input/tree/grid_layout/text/root 的 init
                                      // crates/base/src/lib.rs:247-266
```

1. **必须先 `init` 再建窗口/组件**（`crates/kit/src/lib.rs:175-179`）。
2. 开了 `component` 就**不要**再调 `gpui_kit::base::init(cx)`（`crates/component/src/lib.rs:137`、
   `crates/base/README.md:81-83`）；component 的 init 还会给每个新窗口的 `Root` 注册插件
   `gpui_base::Root::register_plugin::<WindowState>(cx, WindowState::new)`（`crates/component/src/root.rs:22`）。

### 1.6 其余 crate 一句话
`gpui-fps`：`fps_monitor(window, cx) -> FpsOverlay`（`crates/fps/src/lib.rs:83`）。`gpui-webview`：wry 网页视图，
仅 X11/XWayland，浮层要盖网页需 gpui-fast（`crates/webview/README.md:9-30`）。`gpui-shell`：宿主内跑 JS 脚本，
非 DOM/非 Electron，M0（第 3 篇专讲）。`story`/`story-web`：画廊 + 可抄的参考应用（`crates/story/src/main.rs:1-24`）。

## 2. GPUI 编程模型 × React
### 2.1 概念对照总表
| React / Web | gpui-kit / GPUI | 关键差别 | 依据 |
|---|---|---|---|
| 函数组件 | `impl Render for View { fn render(&mut self, window, cx) -> impl IntoElement }` | 视图是**结构体**，返回一次性 element 树 | `examples/hello_world/src/main.rs:6-22`、`website/docs/render.md:9-11` |
| props | 构造函数 / Builder 参数 | 无 props 对象 | `crates/component/src/button/button.rs:250-260` |
| `useState` | 视图字段 + `cx.notify()` | 直接 `&mut self` 改字段，再通知重渲染 | `examples/ai_recipes/src/settings.rs:15-23,87-91` |
| `useReducer` / store | `Entity<State>`：`cx.new` / `read` / `update` | 句柄可克隆共享，状态只一份 | `website/docs/entity.md:11-17` |
| `useRef` | `Entity` / `FocusHandle` / scroll handle | 没有"可变引用存 ref"，用句柄 + context | `website/docs/context.md:13-19` |
| `useEffect` / cleanup | `cx.spawn`、`cx.subscribe`、`cx.observe`；drop `Task`/`Subscription` 即取消，或 `.detach()` | 生命周期由持有者决定（§2.7） | `website/docs/task.md:9-18`、`crates/base/examples/showcase/mod.rs:729` |
| `useContext` | `Global`：`cx.global::<T>()` / `cx.set_global` | 主题就是 Global | `crates/component/src/theme/mod.rs:254`（`impl Global for Theme`） |
| `onClick` | `.on_click(\|event, window, cx\|)` / `cx.listener(...)` | 闭包参数 `(&ClickEvent, &mut Window, &mut App)` | `crates/base/src/button.rs:123-129` |
| `onKeyDown` 监听 | `actions!` + `bind_keys` + 聚焦路径 `.on_action` | 有 Key Context 优先级与冒泡 | `website/docs/action.md:42-90`、`website/docs/keybinding.md:13-26` |
| `cond && <X/>` | `.when(cond, \|this\| …)` / 普通 Rust `if` | `when` 来自 `FluentBuilder` trait | `skills/gpui-kit/references/coding-guides.md:307-315` |
| `map + key` | `.children(iter)` + 稳定 `ElementId` | id 参与焦点/keyed state，必须来自业务 id | `website/docs/element_id.md:9-11,55-59` |
| `<input type=file>` / 下载文件 | `App::prompt_for_paths` / `prompt_for_new_path`（oneshot 异步） | 需在 `cx.spawn` 里 `.await`，无 DOM | `examples/markdown/src/main.rs:1380`、`crates/story/src/stories/data_table_story.rs:1258` |
| CSS / Tailwind | `Styled` 链式 + `cx.theme()` token | 无样式表/选择器/媒体查询 | `website/docs/style.md:9` |
| `<dialog>` / Portal | `Root` + `window.open_dialog` / `open_sheet` / `push_notification` | Root 每**窗口**一个，不是每页一个 | `crates/kit/src/lib.rs:187-195`、`crates/component/src/window_ext.rs:13,75,118` |
| `react-markdown` | `TextView` + `MarkdownPlugin` | 无 DOM/JS 执行面，HTML 解析成 GPUI 元素 | `crates/base/src/lib.rs:196-201`、`crates/base/Cargo.toml:47-48`（html5ever） |
| `fetch` / `axios`、`localStorage` | **均无内建**：自加 `reqwest`；持久化用 `serde_json`+`std::fs`/SQLite | 见 §10 | `crates/base/src/lib.rs:12-91` 无 http/storage 模块 |
| React Router | **无内建**；状态枚举切视图，或 base `NavStack` | 桌面 App 用 sidebar + 主区即可 | `crates/base/src/lib.rs:128（History）、149（NavStack）` |
| `requestAnimationFrame` 循环 | GPUI 自己驱动帧；计时才用 `cx.background_executor().timer` | 不写渲染循环 | `crates/base/src/hover_card.rs:149` |

### 2.2 三个上下文：`App` / `Window` / `Context<Self>`
从 React 过来最容易混的一点。第一方定义（`website/docs/context.md:13-19`）：

| 类型 | 作用域 | 能做什么 |
|---|---|---|
| `Window` | 当前窗口 | 焦点、输入、bounds、绘制、Action 派发 |
| `Context<T>` | 正在更新的 `Entity<T>` | `self` 这个 Entity、`notify`、订阅、Entity 任务 |
| `App` | 整个应用 | Global、创建 Entity、开窗口、应用级 Action/任务 |
| `AsyncApp` / `AsyncWindowContext` | `await` 之后的句柄 | 短暂 re-enter App / 窗口 |

- `Context<T>` **Deref 到 `App`**，所以 `&mut Context<T>` 已能调 App API（`website/docs/context.md:31`）。
- 参数顺序约定 `window, cx`；只改数据的方法只留 `cx`（`website/docs/context.md:53-93`）。
- **绝不要保存** `&mut Window` / `&mut App` / `&mut Context<_>`；跨帧只存句柄：`Entity`、`WeakEntity`、
  `FocusHandle`、scroll handle、业务 id（`skills/gpui-kit/references/coding-guides.md:132-138`）。

### 2.3 `Entity` / `WeakEntity` 与所有权（够用即可）
```text
Entity<Chat>
    ├── read(cx)       → &Chat               // 只读借用
    ├── update(cx, …)  → &mut Chat + Context // 独占借用 + 通知能力
    └── downgrade()    → WeakEntity<Chat>    // 弱引用，避免延长生命周期
```

（`website/docs/entity.md:14-17`；克隆 `Entity` 只复制句柄、不复制数据，`:21-23`。）

三点解释：

1. **为什么到处是 `cx`**：Rust 无 GC，也没有"闭包随手捕获可变对象"。GPUI 把状态访问收口到 `Context`/`App`，
   保证同一时刻只有一个 `&mut T`（`examples/ai_recipes/src/settings.rs:27-34`）。
2. **为什么回调要 `'static`**：`pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self`
   （`crates/base/src/button.rs:123-126`）；闭包不能借用栈上临时值，要么 `move` 进 `Entity` 句柄，要么用 `cx.listener`。
3. **为什么 `render` 里不能 `cx.new`**：实体应在拥有者视图里创建一次，否则每帧重建丢状态
   （`skills/gpui-kit/references/coding-guides.md:167-186`、`website/docs/context.md:141-147`）。

`cx.listener` 把组件回调（如 `(&ClickEvent, &mut Window, &mut App)`）适配回视图方法：内层闭包拿到
`&mut Self` + `&mut Context<Self>`，内部用弱句柄，不会让已关闭的视图存活
（`website/docs/context.md:117-131`、`examples/ai_recipes/src/settings.rs:87-91`）。

### 2.4 `Render` vs `RenderOnce`
| | `Render`（有状态视图） | `RenderOnce`（值型元素） |
|---|---|---|
| 何时用 | 跨帧状态、订阅、异步、焦点 | 纯展示、输入全由调用方给 |
| 签名 | `fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement` | `fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement` |
| 源码例 | `examples/hello_world/src/main.rs:6-7` | `crates/component/src/label.rs:226`、`crates/component/src/button/button.rs:627` |
| React 类比 | 有状态函数组件 | 无状态展示组件 / 一次性 JSX 片段 |

`IntoElement` 是"能放进树里"的约束：`div()`、`Button`、`String`/`SharedString` 都实现了它；只有自绘像素才实现
`Element` trait（墨记不需要）。选择原则见 `skills/gpui-kit/references/coding-guides.md:140-204`。

### 2.5 启动时序：从 `main` 到第一帧
```rust
fn main() {
    gpui_kit::application()                      // ① 平台应用对象
        .with_assets(gpui_kit::assets::Assets)   // ② 注册图标源
        .run(|cx| {                              // ③ 进入事件循环，得到 &mut App
            gpui_kit::init(cx);                  // ④ 主题/全局/组件初始化
            gpui_kit::open_window(               // ⑤ 建窗口并包一层 Root
                WindowOptions::default(), cx,
                |window, cx| cx.new(|cx| AppRoot::new(window, cx)),
            ).expect("failed to open window");
        });
}
```

（`examples/hello_world/src/main.rs:24-33`、`examples/system_monitor/src/main.rs:598-625`；
三阶段总结见 `website/docs/getting-started.md:128-134`。）

| 阶段 | 发生什么 | 依据 |
|---|---|---|
| ①② | `gpui_kit::application()`（即 `platform::application()`）→ `.with_assets` → `.run(\|cx\| …)` 进入事件循环 | `crates/kit/src/lib.rs:199-200`、`crates/assets/src/lib.rs:15-33`、`examples/hello_world/src/main.rs:25` |
| ④ | 主题 Global、组件全局态、base 快捷键上下文就位 | `crates/component/src/lib.rs:131-152`、`crates/base/src/lib.rs:247-266` |
| ⑤ | `cx.open_window` 执行 build 闭包建视图实体，再 `cx.new(\|cx\| base::Root::new(view, window, cx))` | `crates/kit/src/lib.rs:181-196` |
| ⑥ | 返回 `(AnyWindowHandle, Entity<V>)`，`V` 是**你**的视图；之后状态变化 → `cx.notify()` → 重新 `render` → 绘制 | `crates/kit/src/lib.rs:181-196`、`examples/ai_recipes/src/settings.rs:32` |

注意：build 闭包**只执行一次**，`Root` 已固定（`crates/kit/src/lib.rs:175-179`："The builder returns application
content, not another Root."）。窗口选项在 `WindowOptions`，如
`WindowBounds::centered(size(px(680.), px(600.)), cx)`（`examples/system_monitor/src/main.rs:616-619`）。

### 2.6 Action / 快捷键 / 焦点
GPUI 是"**类型化命令 + 键位映射 + 聚焦路径派发**"，不是全局事件监听：

```rust
gpui_kit::actions!(moji, [NewNote, SaveNote]);          // ① 定义命令类型
cx.bind_keys([KeyBinding::new("enter", NewNote, Some("MojiRoot"))]); // ② 绑定：键, 命令, Key Context
div().track_focus(&self.focus).key_context("MojiRoot")   // ③ 焦点 + 上下文 + 处理器
     .on_action(cx.listener(Self::on_new_note))
```

- `gpui_kit::actions!` 生成 `Action` 类型并注册稳定名（`crates/kit/src/lib.rs:52-81`）；带数据的命令用
  `#[derive(Action)] + #[action(namespace = …, no_json)]`，例见 `crates/story/src/lib.rs:39-53`。
- `KeyBinding::new(keys, action, context)`：`keys` 是 `&'static str`，`context` 是可选谓词，`None` 表示全应用
  （`website/docs/keybinding.md:13`）；跨平台主修饰键用 `cx.platform_info().is_mac()` 选 `cmd`/`ctrl`
  （`:24`、`examples/tig/src/app.rs:71-100`）。上下文内层优先、同深度后注册优先，`cx.propagate()` 可放弃消费
  （`:88-101`）。键串解析失败会 **panic**（`:64`）。
- 焦点：`let focus = cx.focus_handle().tab_stop(true); focus.focus(window, cx);`（`website/docs/action.md:47-50`）；
  `Button` 内部用 keyed state 维持稳定 Tab 顺序（`crates/base/src/button.rs:155-158`）。也可直接派发：
  `window.dispatch_action(...)` / `focus_handle.dispatch_action(&action, window, cx)`（`website/docs/action.md:142,236,267`）。

### 2.7 订阅、异步与生命周期
| 需求 | 写法 | 生命周期 |
|---|---|---|
| 监听子 Entity 事件 | `cx.subscribe(&child, \|this, child, event, cx\| …)` | 返回 `Subscription`，存字段，drop 即取消 |
| 事件回调还要 window | `cx.subscribe_in(&child, window, …)` | 同上 |
| 监听 Entity 变化重绘 | `cx.observe(&model, \|_, _, cx\| cx.notify())` | 同上 |
| 异步回 UI | `cx.spawn(async move \|this, cx\| …)` → `Task<T>`；需窗口用 `cx.spawn_in(window, …)` | **drop `Task` 即取消** |
| 后台重计算 | `cx.background_spawn(async move { … })`（数据要 `Send`） | 同上 |
| 防抖/计时 | `cx.background_executor().timer(Duration::from_millis(300)).await` | 跟随所在 Task |

依据：`website/docs/task.md:9-18`、`crates/base/src/hover_card.rs:148-164`、`examples/ai_recipes/src/settings.rs:28-34`。
`Task` 的所有权最易踩坑：`cx.spawn` 的返回值要 `self.task = Some(task)`，或 `.detach()` 表示不跟踪
（`crates/base/examples/showcase/mod.rs:729`）。

### 2.8 `Root` 与浮层
`gpui_kit::open_window` 总把内容视图包进 `base::Root`（`crates/kit/src/lib.rs:187-195`）。`Root` 管窗口级设施：
文本选择层、Focus Trap、Tab/复制键绑定、注册插件的浮层（`crates/base/src/root.rs:120-175,246-278`）；component 的
`WindowState` 插件再加 Dialog/Sheet/Notification 三层（`crates/component/src/root.rs:22,722`）。
React 类比：`Root` ≈ 全局 Portal 容器 + Provider，但每窗口一个且由框架托管；调用示例见 §8.4。
注意 `open_dialog` 的 builder 是"渲染闭包"、可能重复执行，持久 Entity 要在打开前创建
（`crates/component/src/window_ext.rs:40-53`）。

### 2.9 `ElementId`：列表的 key
`ElementId` 是 element 树内的**局部 key**，GPUI 将其与祖先 key 组合成 `GlobalElementId`，用于 keyed state、
焦点、滚动、无障碍身份；它不是 Entity 句柄，也不是 DOM id（`website/docs/element_id.md:9-11`）。

```rust
div().id(("note-row", note.id))                      // 稳定业务 id
Button::new(("delete-note", note.id)).label("删除")   // 复合 key
```
key 必须来自对象身份，不能用翻译后的标题、列表下标或随机数（`website/docs/element_id.md:55-59`、
`skills/gpui-kit/references/coding-guides.md:250-275`）。墨记列表必须用 `note.id`。

## 3. gpui-base 模块地图
### 3.1 四类模块家族
`docs/ARCHITECTURE.md:57-128` 把 base 公开面分四族，比按字母排序有用：

| 家族 | 代表模块 | 特征 |
|---|---|---|
| **语义元素** | Button、Checkbox、Radio、Switch、Toggle、Link、Tabs、Progress、Avatar、Table 部件 | 实现 `IntoElement + Styled + ParentElement + InteractiveElement`，有 id/键盘激活/焦点/无障碍，**外观由调用方给** |
| **复合行为根** | Dialog、AlertDialog、Sheet、Popover、HoverCard、Select、Combobox、DatePicker、Popup、Tooltip | 协调开合、焦点转移、Esc/Enter、遮罩点击、防越界定位 |
| **有状态系统** | Input/Textarea/Editor、Calendar、Tree、Slider、Resizable、Otp、ColorPicker、Toast、NavStack、Dock | 跨帧数据 + 测量/订阅/历史/焦点，状态放 `Entity` 或 keyed state |
| **基础设施** | Positioner、Scrollbar、VirtualList、FocusTrap、AutoScroll、motion、History、geometry、theme_tokens、root | 小接口包深实现，被大量控件复用 |

### 3.2 模块速查表（`crates/base/src/lib.rs:12-91`，共 78 个 `mod`）
| 能力域 | 模块（`crates/base/src/` 下） | 对墨记 |
|---|---|---|
| 控件 | `button`、`checkbox`、`radio`、`radio_group`、`switch`、`toggle`、`toggle_group`、`link`、`tabs`、`slider`、`progress`、`avatar`、`pagination`、`toolbar` | 工具栏按钮、置顶开关、视图 Tab |
| 文本编辑 | `input`（`Input`/`Textarea`/`Editor` 三形态）、`text_selection`、`touch_selection`、`selectable_text`、`text_boundary` | 正文编辑器、可选中的预览 |
| 富文本 | `text`（`TextView`、`markdown`、`markdown_ast`、`html`、`MarkdownPlugin`、`RenderedText`…） | Markdown 预览（替代 marked+DOMPurify） |
| 浮层 | `dialog`、`alert_dialog`、`sheet`、`popover`、`hover_card`、`tooltip`、`popup`、`positioner`、`focus_trap` | 删除确认、Token 弹窗、Tooltip |
| 列表/数据 | `virtual_list`、`table`、`tree`、`scrollbar`、`scrollable_mask`、`scroll_bounce`、`auto_scroll`、`index_path` | 笔记列表、搜索高亮 |
| 布局 | `resizable`、`grid_layout`、`dock`、`nav_stack`、`layout_direction`、`geometry`、`measure`、`element_ext`、`event` | 侧栏/编辑区分栏 |
| 状态/历史 | `history`、`undo_history`、`global_state`、`async_util`（smol channel 再导出）、`observe` | 撤销/重做（可选） |
| 动画 | `motion`（`transition`/`spring`/`Keyframes`/`Presence`）、`animation`、`reduce_motion` | 动效 + 尊重系统减弱动效 |
| 主题 | `theme`、`theme_tokens`、`state_style`、`styled`（`StyledExt`、`h_flex`、`v_flex`） | 颜色/圆角/间距 token |
| 其它 | `calendar`、`color_picker`、`combobox`、`date_picker`、`time_field`、`number_input`、`otp_input`、`questionnaire`、`plot`、`select`、`toast` | 按需取用 |

`pub mod` 稳定路径：`actions`、`animation`、`async_util`、`component_traits`、`dock`、`grid_layout`、`input`、
`motion`、`plot`、`questionnaire`、`slider`、`text`、`theme_tokens`；其余是 `mod` + 顶层 `pub use`。

### 3.3 component 在 base 之上加了什么
- **69 个 `pub mod`**（`crates/component/src/lib.rs:29-97`）：`button`、`input`、`text`、`table`、`dock`、
  `sidebar`、`setting`、`notification`、`form`、`chart`、`command`、`menu`、`diff`、`speech`、`highlighter`…
- **共享 trait**：`Sizable`（`.xsmall()/.small()/.medium()/.large()`）、`Disableable`、`Selectable`
  （`skills/gpui-kit/references/usage.md:395-402`）。
- **主题/外观**：`ActiveTheme`（`cx.theme()`）、`Theme`/`ThemeMode`、`Icon`/`IconName`、`TitleBar`、`WindowExt`、
  i18n（`crates/component/src/lib.rs:99-126`）。
- **10 行启动**：`gpui_component::init(cx)` 把主题投影到 base 并注册全部组件全局态（`crates/component/src/lib.rs:131-152`）。

**选型**：墨记直接用 component；base 只在自绘控件或理解行为来源时深入。两者入口都是 `gpui_kit::init(cx)`。

### 3.4 base **不**提供什么（关键 gap）
| 缺失 | 证据 | 影响 |
|---|---|---|
| HTTP 客户端 | `crates/base/src/lib.rs:12-91` 无 `http` 模块；`reqwest` 只被 shell/fps 内部使用（`Cargo.toml:79-84`、`crates/shell/src/engine/quickjs/standard/fetch.rs:20`） | 墨记自加 `reqwest`，或改内嵌 SQLite |
| 持久化/设置存储 | 无 `storage`/`settings` 模块；`list_settings`、Setting 页面只是 UI 记录（`crates/base/src/lib.rs:43,134`） | `serde_json` + `std::fs`，或 SQLite |
| 文件对话框（组件封装） | base/component 无封装、workspace 无 `rfd`（`Cargo.toml:51-124`）；但门面 re-export 的 GPUI 核心自带 `App::prompt_for_paths` / `prompt_for_new_path`（依赖源码 gpui-pre 0.3.12 `src/app.rs:2032/2045`，不在本仓库） | 直接用 `cx.prompt_for_paths(PathPromptOptions { files, directories, multiple, prompt })` 拿 oneshot，在 `cx.spawn` 里 `.await`（`examples/markdown/src/main.rs:1380`、`crates/story/src/stories/data_table_story.rs:1258`） |
| 异步运行时 / 路由 | 无 tokio（执行器来自 `cx.spawn`，`async_util` 只再导出 smol channel，`crates/base/src/async_util.rs:1-6`）；无路由概念 | 重活用 `cx.background_spawn`；切视图用状态枚举 |

## 4. 平台后端
| 后端 | 入口 | 开关 | 对应用作者的影响 |
|---|---|---|---|
| 桌面原生（macOS/Windows/Linux X11/Wayland） | `gpui_kit::application()` | 默认（`gpui_platform`，features `font-kit,x11,wayland,runtime_shaders`，`Cargo.toml:70`） | 无 |
| Web / WASM | `gpui_kit::web` + `gpui_kit::platform::web_init()` | `wasm32-unknown-unknown`；`web` 仅在 wasm 目标暴露（`crates/kit/src/lib.rs:136-144`） | 独立入口 + 自带字体；单窗口 |
| GPUI Fast | 同一入口 | `features = ["gpui-fast"]`（`crates/kit/Cargo.toml:21`） | **导入/初始化不变**，一次开关切换全部层 |
| 移动 iOS/Android | `Application::with_platform(...)` | 无 `gpui_kit::application`（`crates/kit/src/lib.rs:198-200`） | 需自提供平台后端 |

- 导入不变：门面用 `pub use ::gpui::*` / `pub use ::gpui_fast::*` 切换（`crates/kit/src/lib.rs:100-103`），
  并暴露隐藏常量 `GPUI_FAST` 供上层编译期对齐（`:119-122`）。Web 入口：story-web 的
  `#[wasm_bindgen] pub fn run(...)` 调 `web_init()`、`Application::with_platform(platform)`，再走同一套
  `init` → `open_window`（`crates/story-web/src/lib.rs:82,100-109,144`）。
- Web 的现实边界：官方标注为"展示/试用组件"级，不是成熟分发路径；当前只有**一个 canvas、一个顶层窗口**，
  不支持第二窗口或重开（`website/docs/webassembly.md:9-12,49`）。
- 后端一致性有编译期保护：`gpui-webview` 用 `const _: () = { assert!(…) }` 强制两边 `gpui-fast` 一致
  （`crates/webview/src/lib.rs:31-42`）；shell 靠 feature 传递（`crates/shell/Cargo.toml:20-29`）。

**结论**：墨记只做 native 即可；以后若要 Web 预览，视图代码可复用，但入口与字体要单独做。

## 5. 资源与图标
### 5.1 默认资源
```rust
gpui_kit::application()
    .with_assets(gpui_kit::assets::Assets)   // 注册 AssetSource
    .run(|cx| { … });
```

（`README.md:188-194`、`examples/ai_recipes/src/bootstrap.rs:7-9`）

- `Assets` 内嵌**原始 101 个组件图标**；`AllAssets` 才是全部 1,830 个（`crates/assets/README.md:12-21`、
  `crates/assets/src/lib.rs:34-48`）。默认注册 `Assets` 即可，`AllAssets` 会显著增大二进制。
- 桌面用 RustEmbed 编进二进制；WASM 按需从 CDN 下载并缓存（`crates/assets/src/lib.rs:27-33`）。
  story 画廊用 `AllAssets`（`crates/story/src/main.rs:1-6`），应用不要照抄。

### 5.2 自定义 / 裁剪
```rust
gpui_kit::assets::icon_assets!(AppIcons, [Search, Check, Plus]);  // 只打包用到的
// gpui_kit::application().with_assets(AppIcons)
```

（`crates/assets/src/lib.rs:58-91`；与默认 `Assets` 组合的做法见 `website/docs/assets.md:172`。）

### 5.3 `Icon` / `IconName`
- 完整目录在 `gpui_kit::assets`，component 保留一份兼容枚举（`crates/component/src/icon.rs:11-56`）。
  `Icon::new(IconName::Search).small()`（`crates/component/src/icon.rs:136`、
  `skills/gpui-kit/references/usage.md:189-197`）；`Button::new("add").icon(IconName::Plus)`。
- 运行时换图标风格：`set_icon_resolver(cx, |path, cx| Some(new_path))`（`crates/component/src/icon.rs:86-105`），墨记不需要。

## 6. 主题
### 6.1 全局 Theme 与 `cx.theme()`
- 主题是 GPUI **Global**（`crates/component/src/theme/mod.rs:254`），字段含 `colors`、`light_theme`、`dark_theme`、
  `mode`、`font_family`、`radius`、`scrollbar_mode`、`motion`、`list`、`sheet` 等（`:162-230`）。
- 读取统一走 `ActiveTheme`：`cx.theme().background`（`:44-56`）。
- 写：优先 `Theme::update(cx, |theme| …)`，会同步 colors/tokens/base 投影并刷新所有窗口；
  `Theme::global_mut(cx)` 是"只改一个字段、不同步"的低层入口（`:271-330`）。

### 6.2 明暗切换
```rust
use gpui_kit::component::{Theme, ThemeMode};
Theme::change(ThemeMode::Dark, None, cx);           // 加载该模式注册的主题
Theme::change(ThemeMode::Light, Some(window), cx);  // window 仅为兼容，实际刷新所有窗口
```

- 签名 `pub fn change(mode: impl Into<ThemeMode>, _window: Option<&mut Window>, cx: &mut App)`（`crates/component/src/theme/mod.rs:408-421`）。
- `ThemeMode { Light, Dark }`，`is_dark()` / `name()`，实现 `From<WindowAppearance>` 跟随系统（同文件 `:835-863`）。
  初始化默认 Light（同文件 `:36-41`）。

### 6.3 token 体系（两层）
| 层 | 类型 | 字段样例 | 依据 |
|---|---|---|---|
| 组件颜色 | `ThemeColor`（`Theme` Deref 到它） | `background`、`foreground`、`primary(_foreground)`、`secondary`、`muted(_foreground)`、`accent`、`border`、`input`、`ring`、`destructive`、`success`、`warning`、`info`、`popover`、`sidebar` | `crates/component/src/theme/theme_color.rs:61-70,169-233` |
| 基础语义 token | `SemanticThemeTokens { colors, radius, spacing, typography, shadow }` | `ColorTokens`（`background/foreground/surface/primary/…/selection`）、`RadiusTokens`、`SpacingTokens`、`TypographyTokens`、`ShadowTokens` | `crates/base/src/theme_tokens.rs:12-45` |

墨记现有 CSS 变量（`--color-bg` 等）应映射到 `cx.theme()` 语义 token，**不要**硬编码色值，否则深色模式改两遍。

### 6.4 主题文件与内置主题
- 注册表 `ThemeRegistry`（`crates/component/src/theme/registry.rs:76`），编译期内嵌默认主题
  `include_str!("./default-theme.json")`（`registry.rs:10`）；`load_themes_from_str(&mut self, content: &str)`（`:151`）。
- 文件格式 `ThemeSet { name, author, url, themes: Vec<ThemeConfig> }`（`crates/component/src/theme/schema.rs:25-38`）；
  `ThemeConfig` 含 name/mode/字体/圆角/`colors`/`highlight`（`:40-94`）；
  `Theme::apply_config(&mut self, config: &Rc<ThemeConfig>)` 在 `schema.rs:1078`，通常经
  `Theme::update(cx, |theme| theme.apply_config(&config))` 调用。
- 仓库自带 `themes/*.json` **21 套**（catppuccin、gruvbox、tokyonight…）与 `.theme-schema.json`（title `ThemeSet`，
  `.theme-schema.json:1-19`）；从 JSON 加载主题的完整写法见 `crates/story-web/src/lib.rs:16-45,134-142`。

### 6.5 i18n
组件库用 `rust-i18n` 管自身文案（`crates/component/src/lib.rs:126`），暴露 `locale()` / `set_locale(&str)`
（`:154-162`）。墨记中文 UI 直接写中文字面量即可；中文/CJK 字体在桌面端一般无需处理，Web 端必须自带
（`website/docs/webassembly.md:53-70`）。

## 7. 测试
### 7.1 打开 `test-support`
kit 的 feature 定义在 `crates/kit/Cargo.toml:27`；应用放在 **dev-dependencies**，避免普通构建开启观测代码：
`gpui-kit = { path = "…", features = ["test-support"] }`（`website/docs/test.md:70-80`）。

### 7.2 宏与 API
```rust
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt;

#[gpui_kit::test]
fn typing_updates_preview(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);                        // 初始化组件层
    let (handle, view) = common::open_window(cx, None, |window, cx| {
        cx.new(|cx| Profile::new(window, cx))
    });
    // window.render_frame(cx); window.click("save", cx); window.press("enter", cx);
}
```

（形态与 `crates/kit/tests/ui.rs:58-75` 一致；`cx.update(gpui_kit::init)` 见同文件 `:60`。）

- `#[gpui_kit::test]` 提供 `&mut TestAppContext`（`website/docs/test.md:17,27`）。
- **导入坑**：`use gpui_kit::*;` 会带入 GPUI 的 `test` 宏，可能遮蔽 Rust 内置 `#[test]`；测试模块应显式导入
  （`website/docs/test.md:17`、`crates/kit/src/lib.rs:98-99`）。
- 工具：`TestWindowExt`（`find`/`click`/`hover`/`scroll`/`drag`/`press`/`input`，`crates/kit/src/test.rs:33-73`）、
  `TestQueryExt`（`crates/kit/src/test/query.rs:7`）、`TestSupportExt`（`crates/base/src/observe.rs:20-29`）。
- 测试窗口 fixture 走生产入口：`common::open_window` 调 `gpui_kit::open_window` 并 downcast 到 `Root`
  （`crates/kit/tests/common/mod.rs:1-34`）。

### 7.3 目录结构
| 位置 | 内容 |
|---|---|
| `crates/kit/tests/ui.rs` + `tests/common/mod.rs` | 端到端 UI 测试（输入、按钮、无障碍断言）；fixture 即 `common::open_window` |
| `crates/kit/tests/integration/*.rs` | 按能力分文件：`controls`、`collections`、`dialog`、`menu`、`search`、`exports`… |
| `crates/base/tests/*.rs` | base 层：`element_ext`、`text_host`、`selection_focus`、`html_paragraph_ids` |
| `crates/kit/tests/rendering.rs`、`native_shutdown.rs` | `test = false`，需显式 `--test`；渲染要 Metal/WGPU、shutdown 要桌面会话（`crates/kit/Cargo.toml:100-116`） |
| `examples/ai_recipes/tests/settings.rs` | 真实应用交互测试模板（`website/docs/getting-started.md:160-170`） |

命令：`cargo test -p gpui-kit`（需启用 feature，`crates/kit/Cargo.toml:100-102`）、`cargo test -p gpui-base`
（`crates/base/README.md:317-332`）。

## 8. 最小可运行应用骨架
每个调用都有出处（§8.3），组合方式参考 `website/docs/action.md:42-90` 的 Counter 示例与
`examples/hello_world/src/main.rs`；同构实现 `notes/desktop` 已编译通过（`desktop/BUILD-LOG.md`）。

### 8.1 `Cargo.toml`
```toml
[package]
name = "moji-desktop"
version = "0.1.0"
edition = "2024"
publish = false

[dependencies]
# 本地开发用 path 依赖；发布后改成版本号 "0.9"
gpui-kit = { path = "/home/andy/work/github/gpui-kit/crates/kit" }

[dev-dependencies]
gpui-kit = { path = "/home/andy/work/github/gpui-kit/crates/kit", features = ["test-support"] }
```

（版本/edition 依据 `Cargo.toml:47-52`、`crates/kit/Cargo.toml:5`；依赖写法参考
`examples/hello_world/Cargo.toml:8-10`。）

### 8.2 `src/main.rs`（状态 / Action / 快捷键 / 按钮）
```rust
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _};
use gpui_kit::prelude::FluentBuilder as _;   // 提供 .when(...)
use gpui_kit::{
    AppContext as _, Context, FocusHandle, IntoElement, KeyBinding, ParentElement as _,
    Render, Styled as _, Window, WindowOptions, div, px,
};

// ① 定义命令（actions! 由门面导出，crates/kit/src/lib.rs:52-81）
gpui_kit::actions!(moji, [NewNote, SaveNote]);

struct Note { id: u64, title: String }

struct AppRoot {
    notes: Vec<Note>,
    selected: Option<u64>,
    status: &'static str,
    focus: FocusHandle,
}

impl AppRoot {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle().tab_stop(true);   // 成为 Tab 停靠点
        focus.focus(window, cx);                        // 启动即聚焦，快捷键才生效
        Self {
            notes: vec![Note { id: 1, title: "未命名笔记".into() }],
            selected: Some(1),
            status: "已保存",
            focus,
        }
    }

    fn new_note(&mut self, cx: &mut Context<Self>) {
        let id = self.notes.len() as u64 + 1;
        self.notes.push(Note { id, title: "未命名笔记".into() });
        self.selected = Some(id);
        self.status = "未保存";
        cx.notify();                                    // 通知 GPUI 重渲染
    }

    // ② Action 处理器：签名 (&Action, &mut Window, &mut Context<Self>)
    fn on_new_note(&mut self, _: &NewNote, _: &mut Window, cx: &mut Context<Self>) { self.new_note(cx); }
    fn on_save(&mut self, _: &SaveNote, _: &mut Window, cx: &mut Context<Self>) {
        self.status = "已保存"; cx.notify();
    }
}

impl Render for AppRoot {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // 先复制出 Copy 的 Hsla，避免跨 cx.listener 持有 &Theme
        let (background, foreground) = (cx.theme().background, cx.theme().foreground);
        let (muted, muted_fg) = (cx.theme().muted, cx.theme().muted_foreground);
        let border = cx.theme().border;

        v_flex()
            .size_full()
            .bg(background)
            .text_color(foreground)
            .track_focus(&self.focus)
            .key_context("MojiRoot")                       // 与 KeyBinding 谓词对应
            .on_action(cx.listener(Self::on_new_note))
            .on_action(cx.listener(Self::on_save))
            .child(                                        // 顶部工具栏
                h_flex().h(px(44.)).px_3().gap_2().items_center()
                    .border_b_1().border_color(border)
                    .child("墨记")
                    .child(Button::new("new-note").primary().label("新建")
                        .on_click(cx.listener(|this, _, _, cx| this.new_note(cx)))),
            )
            .child(                                        // 侧栏列表 + 主编辑区
                h_flex().flex_1().min_h_0()
                    .child(v_flex().w(px(240.)).h_full().border_r_1().border_color(border)
                        .children(self.notes.iter().map(|note| {
                            div().id(("note-row", note.id))          // 稳定业务 id
                                .p_2()
                                .when(self.selected == Some(note.id), |row| row.bg(muted))
                                .child(note.title.clone())
                        })))
                    .child(v_flex().flex_1().p_4().gap_2().child("编辑区 / 预览区")
                        .child(div().text_color(muted_fg).child(format!("状态：{}", self.status)))),
            )
    }
}

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            // ③ 键串必须是显式修饰键 + &'static str（`secondary-` 别名只能走
            //    KeyBinding::load，website/docs/keybinding.md:64），故用 cfg 分支。
            cx.bind_keys([
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-n", NewNote, Some("MojiRoot")),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-n", NewNote, Some("MojiRoot")),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-s", SaveNote, Some("MojiRoot")),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-s", SaveNote, Some("MojiRoot")),
            ]);
            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| AppRoot::new(window, cx))
            })
            .expect("failed to open window");
        });
}
```

> 键串/谓词解析失败会 **panic**（`website/docs/keybinding.md:64`），所以写死、可审查；
> 静态场景官方推荐 `cx.platform_info().is_mac()` 在 `cmd`/`ctrl` 间切换（`:24`）。

### 8.3 逐调用核对表
| 代码 | 出处 |
|---|---|
| `gpui_kit::application()` / `.with_assets` / `.run` / `init` / `open_window` | `crates/kit/src/lib.rs:199-200,207-212,181-196`、`examples/ai_recipes/src/bootstrap.rs:7-9` |
| `cx.bind_keys([...])` / `KeyBinding::new` | `examples/system_monitor/src/main.rs:601-608`、`examples/tig/src/app.rs:71-79` |
| `gpui_kit::actions!(ns, [..])` | `crates/kit/src/lib.rs:52-81`、`crates/kit/tests/integration/search.rs:10` |
| `cx.focus_handle().tab_stop(true)` + `.focus(...)` | `website/docs/action.md:47-50`、`crates/base/src/root.rs:338` |
| `.track_focus` + `.key_context` + `.on_action` / `cx.new(...)` | `website/docs/action.md:65-72`、`examples/dock/src/main.rs:545-548`、`examples/ai_recipes/src/settings.rs:27` |
| `impl Render` / `cx.listener` / `cx.notify` | `examples/hello_world/src/main.rs:6-7`、`examples/ai_recipes/src/settings.rs:32,87-91` |
| `Button::new(id).primary().label(...)` | `crates/component/src/button/button.rs:250-260,50-56,382` |
| `cx.theme().background`、`v_flex()`/`h_flex()`、`.when(...)` | `crates/component/src/theme/mod.rs:44-56`、`website/docs/style.md:47-50`、`skills/gpui-kit/references/coding-guides.md:307-315` |
| `.children(iter)`、`.child(format!(...))`、`.border_b_1()`、`.h_full()` | `website/docs/render.md:64-69`、`crates/base/examples/motion/mod.rs:430,418,234` |
| `div().id(("note-row", id))` | `website/docs/element_id.md:55-59` |

### 8.4 骨架之后最常用的三步
```rust
use gpui_kit::component::{WindowExt, notification::Notification};
window.open_dialog(cx, |dialog, _, _| dialog.title("删除笔记").child("此操作不可撤销。"));
window.push_notification(Notification::success("已保存"), cx);
let editor = cx.new(|cx| TextareaState::new(window, cx));   // Entity 在 new 里创建一次
// render: Textarea::new(&self.editor)
```

出处：`crates/component/src/window_ext.rs:13,75,118`、`crates/component/src/notification.rs:203-224`、
`crates/base/src/lib.rs:131`（`input::{Editor, Input, Textarea}`）、`crates/base/examples/showcase/mod.rs:226`。

## 9. Cargo / 版本 / 构建
### 9.1 为什么 GPUI 用精确 pin（`=0.3.12`）
工作区 `Cargo.toml:62-68` 的注释解释了原因：GPUI 以 `gpui-pre-*` 一组"每周快照"发布，任何快照都可能改 API；
此前用 caret 依赖导致每周发布把应用带到 gpui-component 编不过的新快照（#3156）。所以所有 `gpui-pre-*`
都用**精确** `=x.y.z`，与 `Cargo.lock` 一起 bump，`script/check-gpui-pin.ts` 在 CI 校验 pin 是否精确。

具体 pin 见 `Cargo.toml:69-80`（`gpui = { package = "gpui-pre", version = "=0.3.12" }` 等）与
`Cargo.lock:4388-4390`；升级规则：同步改所有 `=x.y.z`、`cargo update`、同 PR 适配上游 API（`CONTRIBUTING.md:27`）。
对墨记：`gpui-fast` 是 `0.1.x` caret 依赖可 `cargo update`；GPUI 快照必须整体对齐；若还想直接依赖 GPUI，
会撞上"两个 GPUI 版本"问题——base README 建议"报类型不兼容时先查是否从 kit 之外引入了 GPUI"
（`crates/base/README.md:58-59`）。

### 9.2 工作区设置
- `edition = "2024"`、`resolver = "2"`、`publish = false`（`Cargo.toml:45-52`）；版本统一 `0.9.1`（`crates/kit/Cargo.toml:5`）。
- 默认成员是 story（`Cargo.toml:2`），所以裸 `cargo run` 打开的是画廊（`README.md:211-217`）。

### 9.3 构建 / 运行
```bash
cargo run -p hello_world          # 最小示例（README.md:236-241）
cargo run                         # 组件画廊 story（README.md:211-217）
cargo run -p example-markdown     # Markdown 示例（README.md:226-232）
cargo test -p gpui-kit            # 需 test-support（crates/kit/Cargo.toml:100-102）
cargo test -p gpui-base && cargo fmt --check && cargo clippy -p gpui-base -- --deny warnings
```

### 9.4 Linux 构建依赖
官方 Ubuntu 24.04 清单（`website/docs/installation.md:31-37`）：

```bash
sudo apt update
sudo apt install -y gcc g++ clang libfontconfig-dev libwayland-dev \
  libwebkit2gtk-4.1-dev libxkbcommon-x11-dev libx11-xcb-dev \
  libssl-dev libzstd-dev libasound2-dev vulkan-validationlayers libvulkan1
```

- 需要 **Rust 1.92+**（锁文件中的 Linux 平台依赖 `oo7 0.6.0` 要求，`website/docs/installation.md:44-46`）。
- 需要可用 Vulkan 驱动与图形会话（Wayland/X11）；只装 `libvulkan1` 不等于有驱动（同上）。`libasound2-dev`
  只被 `speech` 需要，墨记可省；macOS 的 `font-kit` 细节 kit 已替你开启（`website/docs/getting-started.md:64-83`）。

### 9.5 验证状态与限制
- 编译验证：`hello_world` check 通过；`desktop/`（§8 同构实现）check/build 通过（exit 0、0 warning），
  详见 `desktop/BUILD-LOG.md` §3-§4。GUI 像素级渲染未验证（headless VM，无 /dev/dri）。
- GPUI 快照每周变动，任何"记忆里的 API"都可能过期；本文 API 均取自当前源码。
- WASM 后端仅展示级成熟度（§4）。

## 10. 对「墨记」移植的含义
### 10.1 能力对照
| 墨记现状（React） | 位置 | gpui-kit 落点 | 状态 |
|---|---|---|---|
| 侧边栏 + 搜索 + 置顶列表 | `notes/src/components/Sidebar.tsx`、`notes/src/hooks/useNotes.ts:15-23` | `List`/`VirtualList` + `Input`（搜索） | ✅ 有 |
| 编辑区（textarea + 格式按钮） | `notes/src/components/Editor.tsx:32-65` | `Textarea`+`TextareaState`；要行号/高亮用 `Editor`+`EditorState` | ✅ 有 |
| Markdown 实时预览 | `notes/src/components/Preview.tsx`、`notes/src/lib/markdown.ts:18-26` | `TextView` + `MarkdownPlugin`（GFM 表格/任务列表/代码块），高亮可选 `syntect` | ✅ 有（无 DOM，无 XSS 执行面） |
| 工具栏（导入/导出/新建/删除） | `notes/src/components/Toolbar.tsx` | `Button`/`IconButton`/`DropdownMenu`/`Clipboard` | ✅ 有 |
| 删除确认 | `notes/src/components/ConfirmDialog.tsx` | `window.open_alert_dialog` / `open_dialog`（Root 托管） | ✅ 有 |
| Token 弹窗 + 401 处理 | `notes/src/components/ApiDialog.tsx`、`notes/src/App.tsx:48-50` | `open_dialog` + `Input`（password）+ `Notification` | ✅ UI 有 |
| 快捷键 ⌘/Ctrl+S、+N | `notes/src/App.tsx:60-73` | `actions!` + `KeyBinding` + `on_action` | ✅ 有 |
| 保存状态/错误提示 | `notes/src/hooks/useNotes.ts:18-21` | 视图字段 + `cx.notify()` + `push_notification` | ✅ 有 |
| REST API（Bearer Token）+ Token 持久化 | `notes/src/lib/api.ts`、`server/routes/notes.ts` | **无内建 HTTP/存储**：自加 `reqwest`+`serde`，Token 用 `serde_json` 写配置 | ⚠️ 自备 |
| SQLite（better-sqlite3） | `server/db.ts` | **无内建**：保留 REST（A）或内嵌 `rusqlite`（B） | ⚠️ 自备 |
| 导入/导出 .md | `notes/src/App.tsx:80-110` | **GPUI 核心自带**：`cx.prompt_for_paths(...)` / `prompt_for_new_path(&dir, Some("name.md"))` 返回 oneshot，在 `cx.spawn` 里 await；Linux 经 XDG Portal（缺失时报错，`rfd` 仅兜底） | ✅ 有（核心 API） |
| 明暗主题 / 中文界面 | 目前跟随 CSS、系统字体 | `Theme::change(ThemeMode, …)` + 21 套内置主题；中文用系统字体 | ✅ 有 |
| 移动端响应式 | `notes/src/App.tsx:41`（`innerWidth < 800`） | `is_mobile()` 是编译期平台判断；尺寸用 `window.viewport_size()` 条件布局 | ✅ 可做（语义不同） |

### 10.2 结论
1. **UI 层几乎全部有现成组件**：侧栏、列表、编辑器、Markdown、对话框、通知、主题、快捷键都能对上；
   工作量主要在"数据层 + 交互细节打磨"。
2. **数据层是最大缺口**：HTTP、SQLite、Token 安全存储都要自带；推荐见第 5 篇
   （REST + reqwest 起步，SQLite 内嵌作为单机终态）。
3. **不要复刻 CSS**：`styles.css` 是 Web 语义；把颜色/间距/层级映射到 `ThemeColor` + `Styled`。
4. **快捷键/焦点按 GPUI 模型重写**：没有 `addEventListener('keydown')`；用 Action + Key Context，
   把"搜索框是否聚焦"表达为 Key Context 谓词。

> 组件构造器与参数见第 2 篇组件目录；应用范式与可抄代码见第 4 篇；完整迁移阶段计划见第 5 篇。

## 11. 待验证清单
1. `desktop/` 骨架是否按 §8 编译通过？`ctrl-*`/`cmd-*` 各平台实际行为？
2. `Textarea` 的中文 IME 支持程度（`examples/input`、`examples/editor` 可参考，但无 IME 专项测试）。
3. Markdown 预览对 1 MB 级文档的性能（`examples/large-text`、`examples/markdown`）。
4. 数据层选型：保留 Express REST（`reqwest`）还是内嵌 SQLite（`rusqlite`）——见第 5 篇。
5. 文件导入/导出：先验证目标 Linux 会话的 XDG Desktop Portal（gpui 经 portal，缺失才考虑 `rfd`）；Token 存储用配置文件还是 keyring。
6. GPUI 快照升级：按 `script/check-gpui-pin.ts` 流程整体 bump。
