# GPUI Kit 桌面应用实战范式

> 目标读者：把 React 应用「墨记」(`/home/andy/work/github/notes`) 移植为 GPUI Kit 原生桌面应用的工程师。
> 本文不是 API 手册，而是**从仓库里真实可运行的应用/示例抽出来的配方**：每个范式给出 `文件:行号` 引用和最短可用代码。
> 引用路径相对于仓库根目录 `/home/andy/work/github/gpui-kit`（只读）。片段来自仓库原文，仅调整变量名/裁剪无关行；**仓库中不存在的 API 不会出现在这里**。

## 0. 阅读约定与分层心智模型

`gpui-kit` 是唯一应用依赖，它把四层合成一个门面（`crates/kit/src/lib.rs:1-20` 的分层表）：

| 路径 | 实际 crate | 职责 |
| --- | --- | --- |
| `gpui_kit::*` | `gpui`（`gpui-pre-0.3.12`） | 窗口、Element、Entity、Action、异步执行器 |
| `gpui_kit::base` | `gpui-base` | 无主题行为/几何：Root、Dock、TextView、VirtualList、History |
| `gpui_kit::component` | `gpui-component` | 带主题组件库（Button/Input/Editor/Sidebar/dock 皮肤…） |
| `gpui_kit::assets` | `gpui-kit-assets` | 默认图标资源 |

应用侧入口都在 `crates/kit/src/lib.rs`：`open_window`(`:181`)、`init`(`:207`)、`application`(平台 re-export，`:198-206`)。

层级关系：`App`（Global/菜单/keymap/HTTP client）→ `Window`（焦点、dispatch、输入、绘制）→ `Root`（内容 view + 选择层 + 覆盖层）→ 你的 `View`（Entity<T>）→ 子 Entity（列表状态、编辑器状态、输入框状态…）。

## 1. 应用入口与窗口

### 1.1 最小可运行程序（34 行）

`examples/hello_world/src/main.rs:24-33` 是仓库最小的完整程序：

```rust
fn main() {
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx); // 必须先于任何组件功能
        gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Example))
            .expect("Failed to open window");
    });
}
```

`gpui_kit::init` 初始化 base + 主题 + 各组件子系统（`crates/component/src/lib.rs:131-150` 的 `theme::init`、`root::init`、`input::init`、`dock::init`、`notification::init`…）。`open_window` 用 `base::Root` 包住你的 view，因此对话框/Sheet/通知/菜单层自动挂载（`crates/kit/src/lib.rs:181-200`；`AGENTS.md:148-168` 要求不要自己构造 Root、不要手动挂 overlay 层）。

### 1.2 窗口选项：自定义标题栏 + 最小尺寸 + 居中

自定义标题栏必须用 `TitleBar::window_options()` 作基底，否则拖动/双击会和系统标题栏冲突（`crates/component/src/title_bar.rs:84-94`：`titlebar: Some(TitleBar::title_bar_options())` + `app_owns_titlebar_drag: true`，后者见 `:62-68`）。

完整做法（`crates/story/src/lib.rs:132-154`）：居中 + 按显示器裁到 85% + 最小尺寸 + Linux 客户端装饰：

```rust
let window_bounds = Bounds::centered(None, window_size, cx); // window_size 前面按 display.bounds() 裁 85%
let options = WindowOptions {
    window_bounds: Some(WindowBounds::Windowed(window_bounds)),
    window_min_size: Some(gpui_kit::Size { width: px(480.), height: px(320.) }),
    kind: WindowKind::Normal,
    #[cfg(target_os = "linux")]
    window_decorations: Some(gpui_kit::WindowDecorations::Client),
    ..TitleBar::window_options()
};
```

最小示例见 `examples/window_title/src/main.rs:42-53`。

### 1.3 打开窗口并拿到「内容 Entity」

`open_window` 返回 `(AnyWindowHandle, Entity<V>)`：句柄选**窗口**，Entity 选**状态**（`website/docs/window.md:39-74`）。异步上下文里必须在 `cx.update` 中调用：

```rust
// `crates/story/src/lib.rs:156-178`（裁剪）
let (window, _) = cx.update(|cx| gpui_kit::open_window(options, cx, |window, cx| {
    let root = cx.new(|cx| StoryRoot::new(title.clone(), view, window, cx));
    // 打开后把焦点交给根 view，它的 on_action 才会被派发
    let focus_handle = root.focus_handle(cx);
    window.defer(cx, move |window, cx| {
        if window.focused(cx).is_none() { focus_handle.focus(window, cx); }
    });
    root
}))?;
// 之后：window.update(cx, |_, w, _| { w.activate_window(); w.set_window_title(&title); })?;
```

`window.defer(cx, ...)` 延迟到本次更新结束执行；`set_window_title`/`activate_window` 见 `examples/system_monitor/src/main.rs:618-625`。

### 1.4 多窗口、窗口身份与收尾

- 多窗口共享模型 Entity：`website/docs/multi-window.md:60-150`（每窗口一个 `Workspace` Entity + 对共享模型的 `cx.observe`）。
- 拿回 `WindowHandle<Root>`：`examples/dock/src/main.rs:416-462` 的 `new_local`，`window.downcast::<Root>()`，`cx.on_release` 里退出应用（`:452-456`）。
- 应用身份（系统通知/打包需要）：`cx.set_app_identity("com.longbridge.gpui-component.story", "GPUI Component")`（`crates/story/src/main.rs:12-14`）。

### 1.5 墨记 落地

单窗口工作台：`WindowOptions { ..TitleBar::window_options() }` + 自定义 `TitleBar`（标题/搜索/保存状态/设置），最小尺寸建议 `px(880.) × px(560.)`。若要做「独立预览窗口」，再开一个窗口共享同一个 `NotesStore`。

## 2. 根布局：应用外壳（App Shell）

### 2.1 Root 的三层

`base::Root` 渲染顺序固定：文本选择层 → 你的 view → 所有 overlay 插件（绝对定位铺满）：

```rust
// `crates/base/src/root.rs:261-269`
.child(TextSelectionLayer)
.child(self.view.clone())
.child(div().absolute().inset_0().children(self.plugins.iter().map(|p| p.view.clone())));
```

所以**不要**在自己的 view 里再叠 dialog/notification 容器，只管画内容。

### 2.2 侧栏 + 主区 + 状态栏（Story Gallery 的真实外壳）

`crates/story/src/gallery.rs:342-425` 是仓库最完整的一屏外壳：

```rust
// 裁剪自 `crates/story/src/gallery.rs:342-425`
let body = h_flex().flex_row_dir(cx).size_full()
    .child(Sidebar::new("gallery-sidebar").w(px(255.))
        .collapsible(SidebarCollapsible::Offcanvas).collapsed(self.collapsed)
        .header(SidebarHeader::new().child(/* 标题 + 搜索框 */))
        .children(/* SidebarMenu / SidebarMenuItem */))
    .child(content); // v_flex().flex_1().h_full().overflow_x_hidden()

v_flex().size_full()
    .child(div().flex_1().min_h_0().child(body))
    .child(StatusBar::new() /* 侧栏开关、FPS、主题… */)
```

注意 `div().flex_1().min_h_0()`：flex 子项默认按内容撑高，不释放 `min_h_0` 会让内部滚动区失效（`website/docs/coding-guides.md:666-685`：每个滚动区只能有一个 owner，可收缩子项加 `min_w_0`/`min_h_0`）。侧栏三种折叠模式见 `examples/sidebar/src/main.rs:88-130`（`SidebarCollapsible::{Icon, Offcanvas, None}` + `SidebarToggleButton`）。

### 2.3 可拖拽分栏

编辑器示例用 `h_resizable` + `resizable_panel`（`examples/editor/src/main.rs:1160-1175`）：

```rust
use gpui_kit::component::resizable::{h_resizable, resizable_panel};

h_resizable("notes-split")
    .child(resizable_panel().size(px(240.)).child(self.render_note_list(cx)))
    .child(Editor::new(&self.editor).bordered(false).p_0().h(relative(1.))
        .font_family(cx.theme().mono_font_family.clone()).text_size(cx.theme().mono_font_size))
```

Markdown 示例同款：`examples/markdown/src/main.rs:1426-1439`。

### 2.4 响应式与墨记 落地

在 `render` 里读 `window.viewport_size()` 做「三栏/两栏」条件渲染（`Window` 能力见 `website/docs/window.md` 职责表：`bounds`、`viewport_size`、`scale_factor`、`is_window_active`）；切换布局时给每个分支稳定的 `ElementId`，不要复用同一个滚动容器 id。

```
v_flex
├─ TitleBar（标题 / 搜索 / 保存状态 / 设置）
├─ h_flex.items_stretch().flex_1().min_h_0()
│  ├─ Sidebar（笔记列表，Offcanvas 折叠）
│  └─ h_resizable{ Editor（编辑）, TextView（预览） }
└─ StatusBar（字数 / 保存时间 / 令牌状态）
```

## 3. 状态管理：Entity、Global、订阅

### 3.1 Entity 是「保留状态 + 可观察」的单位

```rust
struct NotesStore { notes: Vec<Note>, current: Option<Note>, save_state: SaveState }
impl NotesStore {
    fn select(&mut self, id: NoteId, cx: &mut Context<Self>) {
        self.current = self.notes.iter().find(|n| n.id == id).cloned();
        cx.notify(); // 只通知自己的宿主 view 重绘
    }
}
let store = cx.new(|_| NotesStore { /* ... */ });    // 创建
store.update(cx, |store, cx| store.select(id, cx));  // 改 + 重绘；读用 store.read(cx)
```

创建/读/改/通知的完整说明见 `website/docs/entity.md:136-266`，共享句柄见 `website/docs/multi-window.md:83-120`。

### 3.2 Global：应用级单例（设置、主题、语言、布局方向）

Story 的 `AppState` 是标准写法（`crates/story/src/lib.rs:79-113`）：

```rust
pub struct AppState { pub invisible_panels: Entity<Vec<SharedString>>, pub show_fps_monitor: bool }
impl AppState {
    fn init(cx: &mut App) { cx.set_global::<AppState>(AppState { /* ... */ }); }
    pub fn global(cx: &App) -> &Self { cx.global::<Self>() }
    pub fn global_mut(cx: &mut App) -> &mut Self { cx.global_mut::<Self>() }
}
impl Global for AppState {}
```

主题本身是 Global：`Theme::update(cx, |theme| ...)` 改（`crates/component/src/theme/mod.rs:308`）、`cx.theme()` 读；布局方向同样是 Global（`crates/story/src/title_bar.rs:173-186`）。

### 3.3 订阅：四种钩子

| 目的 | API | 出处 |
| --- | --- | --- |
| 监听子 Entity 事件（`InputEvent`/`ListEvent`/`PanelEvent`…） | `cx.subscribe(&e, |this, e, ev, cx| ...)` | `crates/story/src/gallery.rs:56-63` |
| 事件回调需要 `&mut Window` | `cx.subscribe_in(&e, window, ...)` | `examples/input/src/main.rs:23-33` |
| 只关心「它变了」 | `cx.observe(&e, |this, e, cx| ...)` | `examples/markdown/src/main.rs:1245` |
| 全局变化（主题/设置落盘） | `cx.observe_global::<Theme>(handler)` | `crates/story/src/themes.rs:135-139` |

订阅必须**存进宿主 Entity 的字段**，否则下一帧被 drop：

```rust
// `examples/input/src/main.rs:12-39`（裁剪）
pub struct Example {
    input_state: Entity<InputState>,
    display_text: SharedString,
    _subscriptions: Vec<Subscription>, // 与 Example 同生共死，避免泄漏
}
```

### 3.4 派生状态与缓存边界

- 派生值在 `render` 里算，不要在 `render` 里 `update` 别的 Entity 再 `notify`（会造成 `cx.notify()` 循环，`website/docs/coding-guides.md:951-967`）。
- 昂贵子树用 `Entity::cached(style)` 做视图缓存，父 view 重绘时跳过干净子树（`website/docs/view-cache.md:24-105`），适合墨记预览面板。
- 主题/语言等 Global 变化不会自动脏化 cached 子树，需显式 `notify` 或 `cx.refresh_windows()`（`website/docs/view-cache.md:95-105`、`website/docs/i18n.md:110-140`）。

### 3.5 避免借用冲突的三条硬规则

1. **用内层 `cx`**：`e.update(cx, |state, inner_cx| { inner_cx.notify() })`，闭包里别用外层 `cx`（`skills/gpui-kit/references/gpui/entity-best-practices.md:131-140`）。
2. **同一 Entity 不可重入**：`a.update` 里再 `a.update` 必 panic；不同 Entity 嵌套才安全（`skills/gpui-kit/references/gpui/entity.md:124-146`）。
3. **render 里不碰别的 Entity**：`render_item` 在渲染期运行，读外部 Entity 可能 panic；维护 snapshot 字段，在渲染外更新（`skills/gpui-kit/references/gpui/entity-best-practices.md:66-95`）。

### 3.6 墨记 落地

- `NotesStore`（Entity）：笔记数组 + 当前笔记 + 查询串 + `SaveState` + 保存 revision，对应 React 的 `useNotes`（`notes/src/hooks/useNotes.ts:14-55`）。
- `AppSettings`（Global）：API 地址、Token、主题、语言（对应 `notes/src/lib/api.ts:12` 的 localStorage token）。
- 每窗口一个 `Workspace`（Entity）：布局、焦点、面板开关等纯 UI 状态。

## 4. Action、菜单与快捷键

### 4.1 定义命令

```rust
// `crates/story/src/lib.rs:58-75`
actions!(story, [About, Open, OpenCommandPalette, Quit, ToggleSearch, /* ... */]);

// `crates/story/src/lib.rs:38-44` 带参数命令
#[derive(Action, Clone, PartialEq, Eq, Deserialize)]
#[action(namespace = story, no_json)]
pub struct SelectLocale(SharedString);
```

### 4.2 绑定快捷键 + 全局处理

```rust
// `crates/story/src/lib.rs:258-281`（裁剪）
cx.bind_keys([
    KeyBinding::new("/", ToggleSearch, None),
    KeyBinding::new("ctrl-shift-p", OpenCommandPalette, None),
    #[cfg(target_os = "macos")]
    KeyBinding::new("cmd-o", Open, None),
]);
cx.on_action(|_: &Quit, cx: &mut App| { cx.quit(); });
```

要点（`website/docs/keybinding.md:10-60`）：`KeyBinding::new` 的键串必须是静态串；跨平台主修饰键用 `cx.platform_info().is_mac()` 选 `cmd-`/`ctrl-`（或用 `secondary-` + `KeyBinding::load`）；绑定只在**焦点路径**上的 `key_context` 生效；同键多绑定按 context 深度排序，handler 默认消费、可用 `cx.propagate()` 放行。

### 4.3 元素级 dispatch

```rust
// `crates/story/src/lib.rs:1216-1221`
div()
    .id("story-root")
    .on_action(cx.listener(Self::on_action_select_theme))
    .on_action(cx.listener(Self::on_action_open_command_palette))
    .size_full()
```

`cx.listener` 生成 `&mut Self` 回调；`cx.propagate()` 表示「不处理，交给祖先」（`crates/story/src/lib.rs:1187-1203`）。元素要同时可聚焦：`.track_focus(&self.focus_handle)` + `.key_context("Editor")`（`crates/story/src/title_bar.rs:210-219`）。

### 4.4 菜单栏（Windows/Linux 内置菜单 + macOS 系统菜单）

`crates/story/src/app_menus.rs` 是唯一同时覆盖两条路径的样例：

```rust
// `crates/story/src/app_menus.rs:9-48`（裁剪）
let app_menu_bar = AppMenuBar::new(cx);
cx.set_menus(build_menus(title.clone(), cx));                          // 系统菜单（macOS）
let menus = build_menus(title, cx).into_iter().map(|m| m.owned()).collect();
GlobalState::global_mut(cx).set_app_menus(menus);                      // 窗口内 AppMenuBar
app_menu_bar.update(cx, |menu_bar, cx| menu_bar.reload(cx));
```

菜单项即 Action：`MenuItem::action("Open...", Open)`、`MenuItem::Submenu(Menu { .. })`、`.checked(bool)`、`MenuItem::Separator`（`crates/story/src/app_menus.rs:50-132`）；`AppMenuBar` 自身处理左右/Escape（`crates/component/src/menu/app_menu_bar.rs:18-32`）。

### 4.5 Command Palette（命令面板）

`CommandState` + `CommandEntry`，放进 dialog，`on_select` 做预览、`on_confirm` 做确认（`crates/story/src/lib.rs:1053-1113`）：

```rust
// `crates/story/src/lib.rs:1066-1113`（裁剪）
window.open_dialog(cx, move |dialog, _, _| {
    dialog.close_button(false).overlay_closable(false).p_0().content(move |content, window, cx| {
        content.child(with_command_entries( // story 本地 helper（crates/story/src/lib.rs:894-905）
            Command::new(&theme_palette).bordered(false).placeholder("Search themes...")
                .on_select(/* 预览 */).on_confirm(/* 确认 */),
            entries,
        ))
    })
});
```

条目由 `CommandGroup`/`CommandItem` 组成，可带 `.icon()`/`.checked()`/`.keywords()`/`.action()`（`crates/story/src/themes.rs:186-228`）。

### 4.6 墨记 落地

| React 行为 | GPUI Action |
| --- | --- |
| `Ctrl/Cmd+S` 立即保存 | `SaveNow`，`KeyBinding::new("secondary-s", SaveNow, Some("Notes"))` |
| `Ctrl/Cmd+N` 新建 | `NewNote` |
| `Ctrl/Cmd+F` 搜索 | `FocusSearch`（先看 `window.has_focused_input(cx)` 避免抢输入，`crates/story/src/lib.rs:1193-1196`） |
| `Ctrl/Cmd+K` 命令面板 | `OpenCommandPalette` |

## 5. 异步与后台工作

### 5.1 三种 Task

| 形态 | API | 适合 |
| --- | --- | --- |
| 前台任务（可更新 Entity） | `cx.spawn(async move |this, cx| ...)` | 网络请求、监听循环 |
| 需要 Window 的前台任务 | `cx.spawn_in(window, async move |this, cx| ...)` | 完成后改焦点、弹框、读窗口 |
| 后台任务（CPU/阻塞） | `cx.background_spawn(async move { ... })` | 大文件解析、批量写盘 |

在 `Context<Self>` 里 `spawn` 的闭包参数是 `WeakEntity<Self>`：view 关闭后 `this.update` 返回 `Err`，视为正常取消（`website/docs/task.md:206-240`）。

### 5.2 定时/轮询：用 `Timer`，不要阻塞 UI

```rust
// `examples/system_monitor/src/main.rs:300-314`
cx.spawn(async move |this, cx| {
    loop {
        Timer::after(INTERVAL).await; // smol::Timer，500ms
        let result = this.update(cx, |this, cx| { this.collect_metrics(cx); cx.notify(); });
        if result.is_err() { break; } // view 已销毁
    }
})
.detach();
```

窗口上下文里用 `window.background_executor().timer(Duration::from_secs(10)).await`（`examples/dock/src/main.rs:191-195`）。

### 5.3 防抖保存（墨记自动保存的核心）

React 版是 `saveTimerRef` + revision（`notes/src/hooks/useNotes.ts:26-30`）。GPUI 版把 timer 放进 `cx.spawn`，用替换 `Option<Task<()>>` 取消上一次：

```rust
struct NotesEditor { revision: u64, save_state: SaveState, _save_task: Option<Task<()>> }

impl NotesEditor {
    fn schedule_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.revision = self.revision.wrapping_add(1);
        let (revision, draft) = (self.revision, self.current_text.clone()); // 跨 await 前取出输入
        self.save_state = SaveState::Pending;
        cx.notify();
        // 替换句柄 = 取消上一次防抖
        self._save_task = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(800)).await;
            let result = save_note_http(draft).await; // §5.4
            _ = this.update_in(cx, |this, _, cx| {
                if this.revision != revision { return; } // 丢弃过期结果
                this.save_state = match result {
                    Ok(()) => SaveState::Saved,
                    Err(err) => SaveState::Failed(err.to_string()),
                };
                cx.notify();
            });
        }));
    }
}
```

三个要点都有官方出处：替换句柄即取消（`website/docs/task.md:241-252`）、跨 `await` 前提取输入（`:206-212`）、revision 拒绝过期结果（`:273-306`）。

### 5.4 HTTP：给 GPUI 装上客户端

GPUI 的图片/资源加载走 `cx.http_client()`，应用启动时装 `reqwest_client`（`crates/story/src/lib.rs:250-252`、`examples/text_max_lines/src/main.rs:243-246`）：

```rust
let http_client = reqwest_client::ReqwestClient::user_agent("moji-desktop").unwrap();
cx.set_http_client(std::sync::Arc::new(http_client));
```

墨记服务端仍是 Express + SQLite。两条路线：

1. **保留 REST（推荐）**：把 `notes/src/lib/api.ts` 的 `fetch` 换成 reqwest 请求，`Authorization: Bearer <token>` 头照搬；请求数据 `Send` 进 `background_spawn`，回来 `this.update` 写回 Entity。
2. **本地直连 SQLite**：GPUI Kit **不提供** SQLite/ORM（§6.4），需自加 `rusqlite`，DB 访问全部放 `background_spawn`。

### 5.5 状态机与错误呈现

官方要求显式 idle/loading/loaded/failed，而不是只打日志（`website/docs/task.md:309-316`、`website/docs/coding-guides.md:599-620`）。墨记的 `SaveState = 'saved' | 'unsaved' | 'saving' | 'error'`（`notes/src/hooks/useNotes.ts:6`）可直接映射为 Rust enum，渲染到 `StatusBar`，失败时 `window.push_notification(Notification::error(...))`。

## 6. 数据持久化

### 6.1 Story 的 JSON 状态文件（主题/圆角/滚动条）

`crates/story/src/themes.rs` 是完整闭环：启动读 JSON → 应用 → 观察 Global 写回：

```rust
// `crates/story/src/themes.rs:14-59`（裁剪）
const STATE_FILE: &str = "target/state.json";
#[derive(Debug, Clone, Serialize, Deserialize)]
struct State { theme: SharedString, radius: Option<f32>, scrollbar_mode: Option<ScrollbarMode> }

fn save_state(cx: &mut App) {
    let state = State {
        theme: cx.theme().theme_name().clone(),
        radius: Some(cx.theme().radius.as_f32()),
        scrollbar_mode: Some(cx.theme().scrollbar_mode),
    };
    if let Ok(json) = serde_json::to_string_pretty(&state) { std::fs::write(STATE_FILE, json).ok(); }
}
// `:100-139`：读出 state → 应用 → 观察 Global 写回
cx.observe_global::<Theme>(save_state).detach();    // 主题变 → 落盘
cx.observe_global::<AppState>(save_state).detach(); // 设置变 → 落盘
```

**注意**：它写到 `target/state.json`，那是仓库内示例路径；生产应用不应写进构建目录（§6.4）。

### 6.2 Dock 布局持久化（版本号 + 降级提示 + 防抖）

`examples/dock/src/main.rs:72-106`：`DockSkin::dock_area(id, Some(version), ...)` → `load_layout` 失败则重置默认 → 订阅 `DockEvent::LayoutChanged` 存盘 → `cx.on_app_quit` 再存一次。

```rust
// `examples/dock/src/main.rs:184-217`（裁剪）
self._save_layout_task = Some(cx.spawn_in(window, async move |story, window| {
    window.background_executor().timer(Duration::from_secs(10)).await;
    _ = story.update_in(window, move |this, _, cx| {
        let state = dock_area.read(cx).dump(cx);
        if Some(&state) == this.last_layout_state.as_ref() { return; }
        Self::save_state(&state).unwrap();
        this.last_layout_state = Some(state);
    });
}));
```

版本不一致时用 `window.prompt(PromptLevel::Info, ..., &["Yes", "No"], cx)` 询问是否重置（`:229-247`）；`DockAreaState` 靠 `dump(cx)` / `load(state, window, cx)` 往返（`:212-262`）。

### 6.3 设置页：`Settings` / `SettingPage` / `SettingItem`

把「Global 读写」封装成 getter/setter 闭包，适合墨记设置面板（`crates/story/src/stories/settings_story.rs:150-190` 裁剪）：

```rust
SettingPage::new("General").resettable(true)
    .groups(vec![SettingGroup::new().title("Appearance").items(vec![
        SettingItem::new("Dark Mode", SettingField::switch(
            |cx: &App| cx.theme().mode.is_dark(),
            |val: bool, cx: &mut App| Theme::change(
                if val { ThemeMode::Dark } else { ThemeMode::Light }, None, cx),
        ).default_value(false)).description("Switch between light and dark themes."),
        SettingItem::new("Auto Switch Theme", SettingField::checkbox(
            |cx: &App| AppSettings::global(cx).auto_switch_theme,
            |val: bool, cx: &mut App| AppSettings::global_mut(cx).auto_switch_theme = val,
        )),
    ])])
```

同一 API 支持 `dropdown`（`:191-219`），外壳是 `Settings::new("app-settings").pages(...)`（`:519-525`）。

### 6.4 明确的缺口（必须自己补）

| 需求 | 仓库现状 | 建议 |
| --- | --- | --- |
| 应用数据目录 | **无 helper**；示例直接写 `target/*.json`（`crates/story/src/themes.rs:14`、`examples/dock/src/main.rs:39-42`） | 用 `dirs`（story 已依赖，见 `crates/story/Cargo.toml`）拼 `data_dir()/moji/`，写临时文件再原子 rename |
| SQLite / 笔记数据库 | **无任何 SQLite 依赖或封装** | 自加 `rusqlite`，DB 调用放 `background_spawn`；或走 §5.4 的 REST |
| 密钥/Token 安全存储 | **无 keychain / secret-service 封装** | Token 存 0600 JSON，或引入 `keyring` 类第三方 crate；不要学 Web 版塞 localStorage |
| 通用 KV 存储 | 仅 `gpui-shell` 内部 `Storage`（JSON + revision + 原子写，`crates/shell/src/storage.rs:59-100`、`:231-300`） | 实验性脚本宿主内部件，不是应用 API；但「单写者 + revision + `<path>.tmp`」思路可借鉴 |

## 7. 对话框、Sheet、通知与焦点陷阱

### 7.1 `WindowExt`：窗口级覆盖层唯一入口

`crates/component/src/window_ext.rs:13-142` 定义全部能力：

| 方法 | 作用 |
| --- | --- |
| `open_dialog(cx, build)` / `open_alert_dialog(cx, build)` | 模态框 / 带图标确认框 |
| `open_sheet(cx, build)` / `open_sheet_at(placement, ...)` | 侧边抽屉 |
| `has_active_dialog` / `close_dialog` / `close_all_dialogs` | 查询/关闭 |
| `push_notification(note, cx)` | 应用内 toast（可转系统通知） |
| `remove_notification::<T>` / `remove_notification1` / `clear_notifications` | 按类型/键清理 |
| `notifications(cx)` | 当前通知列表（铃铛 badge，`crates/story/src/title_bar.rs:61`） |
| `focused_input(cx)` / `has_focused_input(cx)` | 当前焦点输入框 |

### 7.2 对话框的正确写法（builder 会被多次调用！）

`open_dialog` 的闭包是**渲染闭包**，可能重复执行；持久 Entity 必须在外面创建，焦点只设一次：

```rust
// `crates/component/src/window_ext.rs:58-74` 文档示例
let input = cx.new(|cx| InputState::new(window, cx).placeholder("URL"));
let initial_focus = Cell::new(true);
window.open_dialog(cx, move |dialog, window, cx| {
    if initial_focus.replace(false) {
        input.focus_handle(cx).focus(window, cx);
    }
    dialog.title("Import").child(Input::new(&input))
});
```

简化用法见 `examples/dialog_overlay/src/main.rs:10-34`；确认框用 `window.open_alert_dialog(cx, |alert, _, _| alert.title("About").description(...))`（`crates/story/src/lib.rs:279-292`）。

### 7.3 通知（toast）

```rust
// `crates/story/src/lib.rs:1023-1034`
struct Info;
let note = Notification::new().message("You have clicked panel info.").id::<Info>();
window.push_notification(note, cx);
```

`Notification` 还有 `info/success/warning/error`（`crates/component/src/notification.rs:197-232`）、`title`(`:250`)、`icon`(`:258`)、`placement(Anchor)`(`:273`)、`autohide(bool)`(`:321`)、`on_click`(`:327`)、`action(builder)`(`:347`)、`.system()` / `.in_app_and_system()`（`:306-318`）。`.id::<T>()` = 同一事件只留一条；`.id1::<T>(key)` = 每个任务一条。

系统通知还需 `cx.set_app_identity(...)`，且 macOS 只有真实 `.app` 包能弹（`website/docs/system-notification.md:41-62` 的平台表）。**GPUI 只保留一个 `on_system_notification_response` handler，`gpui_kit::init` 已装好组件版，不要覆盖**（同文 `:112-118`）。

### 7.4 焦点陷阱

自定义 modal 容器挂 `.focus_trap(id, &handle)`，Tab 在容器内循环（`examples/focus_trap/src/main.rs:76`、`:109`）：

```rust
div()
    .child(Button::new("trap1-1").label("Trap 1 - Button 1"))
    .child(Button::new("trap1-2").label("Trap 1 - Button 2"))
    .focus_trap("trap1", &self.trap1_handle)
```

但 `focus_trap` **不是**完整 modal 生命周期：不负责打开、不负责初始焦点、不负责关闭后恢复（`website/docs/focus.md:130-148`）。普通弹窗直接用 Dialog/Sheet，它们自带 modal 焦点行为。

### 7.5 墨记 落地

- `ConfirmDialog`（删除笔记）→ `open_alert_dialog` + `.warning()`，确认后 `window.close_dialog(cx)`。
- `ApiDialog`（地址/Token）→ 外面建好 `Entity<InputState>`，`open_dialog` 里只 `Input::new(&state)`。
- 保存失败/断网 → `Notification::error(...).id::<SaveFailed>()`。
- 首次 401 → 打开 ApiDialog（对应 `notes/src/hooks/useNotes.ts:45-51` 的 `needsAuth`）。

## 8. 富文本与 Markdown

### 8.1 两种 Markdown 用法

| 用法 | API | 场景 |
| --- | --- | --- |
| 一次性字符串 | `TextView::markdown("id", src)` / `text::markdown(src)` | 关于框、静态说明（`crates/story/src/lib.rs:283-287`、`crates/component/src/text/compat.rs:527`） |
| 持久状态（可流式更新） | `cx.new(|cx| TextViewState::markdown(src, cx))` + `TextView::new(&state)` | 预览面板、流式生成 |

```rust
// `examples/stream-markdown/src/main.rs:24-45`（裁剪）
let markdown_state = cx.new(|cx| TextViewState::markdown("# Streaming Markdown Parse\n\n", cx));
let _task = cx.spawn(async move |weak_self, cx| {
    while let Ok((replay_id, chunk)) = rx.recv().await {
        _ = weak_self.update(cx, |this, cx| {
            if replay_id != this.replay_id { return; }
            this.markdown_state.update(cx, |state, cx| state.push_str(&chunk, cx));
            this.scroll_handle.scroll_to_bottom();
        });
    }
});
```

`TextViewState` 还有 `set_text`/`rendered_text()`/`set_range_highlights(...)`/`reveal_range(...)`（`crates/base/src/text/state.rs:340`/`:662`/`:686`/`:722`）。搜索高亮就是这套（`examples/markdown/src/main.rs:1304-1336`）：

```rust
self.text_view.update(cx, |state, cx| {
    if state.rendered_text() != searched { return Ok(()); } // 内容变了，旧范围失效
    state.set_range_highlights(highlights, cx)?;
    state.reveal_range(current, cx)?;
    Ok::<_, RangeHighlightError>(())
});
```

`TextView` 的渲染选项：`.selectable(true)`（跨组件文本选择，`examples/text_selection/src/main.rs:46-48`）、`.scrollable(...)`、`.link_tooltip(...)`（`examples/link_tooltip/src/main.rs:20-31`）、`.stream_fade(bool)`（`examples/stream-markdown/src/main.rs:127-129`）；复制可按渲染文本或 Markdown 源码（`SelectionFormat`，`website/base/text-view.md:345-360`）。

### 8.2 代码编辑器 `EditorState` + `Editor`

```rust
// `examples/editor/src/main.rs:695-707`
let editor = cx.new(|cx| EditorState::new(window, cx)
    .language(default_language.name().to_string()).line_number(true).indent_guides(true)
    .tab_size(TabSize { tab_size: 4, hard_tabs: false }).soft_wrap(false)
    .default_value(include_str!("../fixtures/test.rs")).placeholder("Enter your code here..."));
// `:1167-1174`
Editor::new(&self.editor).readonly(self.readonly).bordered(false).p_0().h(relative(1.))
    .font_family(cx.theme().mono_font_family.clone()).text_size(cx.theme().mono_font_size)
```

运行时配置：`set_highlighter(language, cx)` / `set_value(code, window, cx)`（`examples/syntect/src/main.rs:160-166`）、`set_line_number`(`:13326`)、`set_soft_wrap`(`:13094`)、`set_folding`(`:13255`)、`set_readonly`(`:1465`)——均在 `crates/base/src/input/base/state.rs`。查找栏用 `.searchable(true)`（`examples/markdown/src/main.rs:1210`）。内建诊断/LSP/折叠/装饰见 `docs/ARCHITECTURE.md:317-345`。

### 8.3 语法高亮选型

feature 决定后端：默认 tree-sitter 系列（`crates/kit/Cargo.toml:36` 及逐个语言 feature），可选 `syntect`（`:39`，约 200 种语言、几 MB、无语法树，示例见 `examples/syntect/src/main.rs:1-6`）。墨记只需要 Markdown 与纯文本，默认 tree-sitter 的 markdown 语法即可。

### 8.4 墨记 落地

- 编辑区：`EditorState::new(window, cx).language(Language::Markdown).line_number(true).soft_wrap(true).searchable(true)`（对应 `examples/markdown/src/main.rs:1202-1213`）。
- 预览区：`TextViewState` + 300ms 防抖 `set_text`，长文档再套 `Entity::cached`。
- 大纲/滚动同步：`VirtualList` 列章节 + `reveal_range` 跳转。

## 9. 列表、表格与虚拟化

### 9.1 `List` + `ListDelegate`（笔记列表首选）

```rust
// `crates/component/src/list/delegate.rs:10-47`（接口核心，其余方法有默认实现）
pub trait ListDelegate: Sized + 'static {
    type Item: Selectable + IntoElement;
    fn items_count(&self, section: usize, cx: &App) -> usize;
    fn render_item(&mut self, ix: IndexPath, window: &mut Window, cx: &mut Context<ListState<Self>>) -> Option<Self::Item>;
    fn perform_search(&mut self, query: &str, window: &mut Window, cx: &mut Context<ListState<Self>>) -> Task<()> { Task::ready(()) }
    fn set_selected_index(&mut self, ix: Option<IndexPath>, window: &mut Window, cx: &mut Context<ListState<Self>>);
}
```

组装与事件（`crates/story/src/stories/list_story.rs:612-627`、`:805-810`）：

```rust
let company_list = cx.new(|cx| ListState::new(delegate, window, cx).searchable(true));
let _subscriptions = vec![cx.subscribe(&company_list, |_, _, ev: &ListEvent, _| match ev {
    ListEvent::Select(ix) => { /* ... */ }
    ListEvent::Confirm(ix) => { /* ... */ }
    ListEvent::Cancel => { /* ... */ }
})];
List::new(&self.company_list).flex_1().w_full().border_1().border_color(cx.theme().border)
```

分页/无限加载：覆写 `has_more` / `load_more_threshold` / `load_more`（`crates/component/src/list/delegate.rs:145-170`，`load_more` 在后台任务里被调用）；空态/加载态钩子见 `render_empty`(`:74`)、`loading`(`:104`)、`render_loading`(`:110`)。

### 9.2 `DataTable` + `TableDelegate`

进程表是完整样板（`examples/system_monitor/src/main.rs:88-239`）：

```rust
// `:99-110`
columns: vec![
    Column::new("pid", "PID").width(70.).sortable(),
    Column::new("name", "Name").width(380.).sortable(),
    Column::new("cpu", "CPU %").width(80.).sortable().sort(ColumnSort::Descending),
],
// `:279-283`、`:462-466`
let process_table = cx.new(|cx| TableState::new(delegate, window, cx).col_selectable(false).col_movable(false));
DataTable::new(&self.process_table).bordered(false).stripe(true).small()
```

排序回调在 delegate 的 `perform_sort`（`:222-238`）。表格嵌在可滚动页面时看 `examples/table_in_scrollable/src/main.rs:92-104`（表格外层给固定高度，滚到边界才滚外层）。

### 9.3 虚拟化：等高 vs 可变高

| 方案 | 适用 | 引用 |
| --- | --- | --- |
| `uniform_list`（GPUI 内建） | 行等高，偏移可乘算 | 表格内部即用它（`crates/component/src/table/state.rs:2864`） |
| `gpui_kit::base::VirtualList` / `v_virtual_list` | 行高不同，需先给尺寸表 | `website/base/virtual-list.md:27-60` |

```rust
// `website/base/virtual-list.md:33-47`
use gpui_kit::base::{v_virtual_list, VirtualListScrollHandle};

let sizes = Rc::new(vec![size(px(280.), px(32.)); 100_000]);
v_virtual_list(cx.entity(), "customers", sizes, |_this, range, _window, _cx| {
    range.map(|ix| div().h_8().px_2().child(format!("Customer {ix}"))).collect()
})
.track_scroll(&self.scroll_handle)
.size_full();
```

尺寸表长度即 item 数；纵向列表只读 `height`；`VirtualListScrollHandle::scroll_to_item` 支持未渲染过的索引（`website/base/virtual-list.md:54-90`）。**虚拟列表必须有有界父容器**，否则退化为全量布局（同文 `:108-116`）。

### 9.4 墨记 落地

笔记列表用 `List` + `.searchable(true)`：搜索框、选中、Enter 确认、右键、懒加载开箱即用。标题两行 + 置顶标记用 `ListItem` 的 `.selected()`/`.suffix()`（`crates/component/src/list/list_item.rs:46-133`）。固定导航才用 `SidebarMenu`（`examples/sidebar/src/main.rs:27-45`）。

## 10. Dock 与多面板布局

### 10.1 模型

Dock 在 `gpui-base`，`crates/component/src/dock` 只是皮肤（`AGENTS.md:186-206`）：`LayoutTree`（纯数据，唯一真相）→ `DockArea`（持有 center + 四个 dock，reconcile 成 Entity 缓存）→ `Panel`（行为在 base、表现在 component）→ `PanelRegistry`（把持久化的 `panel_name` 还原成类型）。

```rust
// `website/base/dock.md:55-78`
let area = cx.new(|cx| DockArea::new("workspace", Some(1), window, cx).with_renderer(Rc::new(MySkin)));
area.update(cx, |area, cx| {
    area.set_center(DockLayout::h_split()
        .child(DockLayout::tabs().panel(files.clone()), Some(px(240.)))
        .child(DockLayout::tabs().panel(editor.clone()), None), window, cx);
    area.set_dock(DockPlacement::Bottom, DockLayout::tabs().panel(terminal.clone()), window, cx);
});
```

### 10.2 component 层：`DockSkin` + `register_panel`

Story 的面板可持久化（`crates/story/src/lib.rs:305-333`）：`register_panel(cx, PANEL_NAME, |context, window, cx| { ... panel_handle(view) })`，从 `PanelInfo::Panel(value)` 反序列化出面板描述。面板同时实现 `BasePanel`（行为：`panel_name/visible/closable/dump`，`:781-824`）、`Panel`（表现：`title/toolbar_buttons/dropdown_menu`，`:826-873`）、`EventEmitter<PanelEvent>` 与 `Focusable`。**`panel_name` 发布后不可改**，它是反序列化的键（`website/base/dock.md:154-168`）。

### 10.3 常用操作

`set_center`/`set_dock`/`add_panel`/`move_panel`/`split_at`/`toggle_dock`/`set_dock_size`/`set_dock_collapsible`/`set_zoomed_in`（`website/base/dock.md:188-232`）；`DockAreaState` 用 `dump`/`load` 往返，配 `version` 迁移（`examples/dock/src/main.rs:212-262`）；侧栏开关放 StatusBar（`:555-592`）。

### 10.4 墨记 该不该用 Dock？

「列表 + 编辑 + 预览」三栏：`Sidebar` + `h_resizable` 足够。只有要做「多标签笔记 + 拖动分屏 + 底部大纲面板 + 布局记忆」时才上 Dock（成本：实现 Panel trait + 持久化注册表）。

## 11. 原生能力盘点

| 能力 | 有? | 真实 API / 出处 |
| --- | --- | --- |
| 自定义标题栏 | ✅ | `TitleBar::new().child(...)`（`crates/component/src/title_bar.rs:44-94`、`examples/window_title/src/main.rs:13-23`） |
| 窗口内菜单栏（Win/Linux） | ✅ | `AppMenuBar::new(cx)` + `reload(cx)`（`crates/component/src/menu/app_menu_bar.rs:34-61`） |
| 系统菜单（macOS） | ✅ | `cx.set_menus(Vec<Menu>)`（`crates/story/src/app_menus.rs:38`） |
| OS 原生弹出菜单（可越出窗口） | ✅ | `NativeMenu::new().menu(..).separator().show(position, window, cx)`（`crates/component/src/native_menu/mod.rs:1-30`） |
| 剪贴板写/读 | ✅ | `cx.write_to_clipboard(ClipboardItem::new_string(t))`（`crates/base/src/root.rs:230-239`）；`cx.read_from_clipboard()`（`crates/base/src/input/base/state.rs:3274-3303`） |
| 打开 URL | ✅ | `cx.open_url("https://...")`（`crates/story/src/title_bar.rs:96`）；链接默认走 `App::open_url`（`crates/base/src/text/text_view.rs:213`） |
| 文件选择 / 另存为 | ✅（GPUI 原生，非 rfd） | `cx.prompt_for_paths(PathPromptOptions { .. })`（`examples/markdown/src/main.rs:1380-1385`）；`cx.prompt_for_new_path(dir, Some("export.csv"))`（`crates/story/src/stories/data_table_story.rs:1252-1272`） |
| 平台 Yes/No 消息框 | ✅ | `window.prompt(PromptLevel::Info, msg, None, &["Yes","No"], cx)` → `Receiver<usize>`（`examples/dock/src/main.rs:230-247`） |
| 应用内 / 系统通知 | ✅ | §7.3；`website/docs/system-notification.md` |
| 系统托盘图标 | ❌ 无 | 需平台 crate |
| Keychain / 凭据 | ❌ | §6.4 |
| SQLite | ❌ | §6.4 |
| 自动更新 | ❌（非 kit feature） | `website/docs/auto-update.md` 建议应用侧引入 `self_update`，kit 只提供 UI/任务工具 |

打开文件的完整异步流程：

```rust
// `examples/markdown/src/main.rs:1379-1403`（裁剪）
let paths = cx.prompt_for_paths(PathPromptOptions {
    files: true, directories: true, multiple: false, prompt: Some("Select a Markdown file".into()),
});
// input_state = self.input_state.clone()（略）；返回 Receiver，await 后才拿到路径
cx.spawn_in(window, async move |_, window| {
    let path = paths.await.ok()?.ok()??.iter().next()?.clone();
    let content = std::fs::read_to_string(&path).ok()?;
    window.update(|window, cx| { _ = input_state.update(cx, |s, cx| s.set_value(content, window, cx)); }).ok();
    Some(())
}).detach();
```

## 12. 测试与 CI

### 12.1 两种测试层级

| 层级 | 入口 | 用途 |
| --- | --- | --- |
| 纯逻辑 | 普通 `#[test]` | 排序、revision、JSON 序列化 |
| UI 集成（无头窗口） | `#[gpui_kit::test]` + `TestAppContext` | 实体/订阅/Action/异步 + 真实点击、键盘、焦点、布局 |

规则：`test-support` 与主依赖使用完全相同的 path/版本；测试模块显式导入 Kit 类型，**不要 `use gpui_kit::*;`**（会遮蔽内置 `test` 宏，`skills/gpui-kit/references/gpui/test.md:20-40`）。

### 12.2 一个真实 UI 测试（`crates/kit/tests/ui.rs:58-98`）

```rust
#[gpui_kit::test]
fn saves_a_profile_through_the_ui(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (handle, profile) = common::open_window(cx, Some(size(px(640.), px(480.))), |window, cx| {
        cx.new(|cx| Profile { name: cx.new(|cx| InputState::new(window, cx)), submitted: None })
    });
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("name", cx);
        window.input("Ada 中文", cx);
        assert_eq!(window.find("name").value(), Some("Ada 中文"));
        window.press("backspace", cx);
        window.click("save", cx);
        assert_eq!(window.find("status").label(), Some("Saved: Ada 中"));
    }).unwrap();
    cx.update(|cx| assert_eq!(profile.read(cx).submitted.as_deref(), Some("Ada 中")));
}
```

被测 view 里可观察节点：`.id("status").role(gpui_kit::Role::Status).test_support().aria_label(text)`，`.test_support()` 要在 `.track_focus(...)` 之前（`crates/kit/tests/ui.rs:47-54`、`skills/gpui-kit/references/gpui/test.md:60-72`）。

### 12.3 查询、交互与断言

`window.find(id)`/`try_find`/`find_all`/`within(scope)`；`click`/`right_click`/`double_click`/`hover`/`click_at(offset)`/`drag_to`/`scroll`；`press("secondary-a")`/`input(text)`（`skills/gpui-kit/references/gpui/test.md:150-200`）。断言属性来自原生 accessibility：`checked()`/`selected()`/`expanded()`/`value()`/`label()`/`focused()`/`bounds()`/`visible()`。

交互 helper 会刷新帧；但外部 Entity 更新、焦点变化、resize 后要自己 `window.render_frame(cx)`。延迟动作 `cx.run_until_parked()` 或 `cx.wait_for(handle, duration, |window, _| ...).await`（同文 `:280-310`）。定时器要测「到期前」与「到期后」。

### 12.4 渲染测试与手测

- 显式渲染目标：`cargo test -p gpui-kit --features test-support --test rendering --locked`（macOS Metal / Linux WGPU，Windows 跳过；`skills/gpui-kit/references/gpui/test.md:347-348`）。
- 真实窗口系统（焦点/键盘/IME/菜单）按 `docs/ACCESSIBILITY-UI-TESTING.md:10-30`：用 macOS accessibility tree 驱动，`./script/run-story-macos` 构建签名 `.app`，禁止裸 `cargo run` 做手测。
- CI：`cargo test --all`（`AGENTS.md:82-89`）；`script/check-gpui-pin.ts` 校验 GPUI 快照 pin（`Cargo.toml:38-50` 注释）。

### 12.5 墨记 最小测试清单

1. 新建笔记 → 列表出现、选中、编辑器清空；
2. 编辑触发 800ms 防抖 → `SaveState::Saved`，revision 不倒退；
3. 搜索过滤 → 命中为空显示空态；
4. 删除确认框 → 取消不删、确认删除并清空当前笔记；
5. 401 → 弹 ApiDialog；填 Token 后重试成功；
6. 断网保存失败 → `SaveState::Failed` + toast，恢复后可重试。

## 13. 从零到可运行 Checklist

```text
[ ] 1. cargo new moji-desktop --bin
[ ] 2. Cargo.toml: gpui-kit = { path = "../gpui-kit/crates/kit" }（或 version="0.9.1"；UI 测试则 dev-deps 同源 + test-support）
[ ] 3. 平台依赖按 website/docs/installation.md；macOS 文字渲染依赖 gpui-pre-platform 的 font-kit，gpui-kit 已开启（getting-started.md:54-78）
[ ] 4. main.rs: application().with_assets(assets::Assets).run(|cx| { init(cx); set_app_identity(..); open_window(..) })
[ ] 5. WindowOptions: TitleBar::window_options() + window_min_size + Bounds::centered
[ ] 6. 根 view: v_flex{ TitleBar, h_flex{Sidebar, h_resizable{Editor, TextView}}, StatusBar }
[ ] 7. Entity 拆分: NotesStore(领域) / Workspace(窗口 UI) / AppSettings(Global)
[ ] 8. Action+快捷键: SaveNow/NewNote/FocusSearch/OpenCommandPalette，bind_keys + key_context + on_action
[ ] 9. 数据: REST(reqwest) 或本地 SQLite(rusqlite)，全部 background_spawn；revision 拒绝过期
[ ] 10. 自动保存: Option<Task<()>> 防抖 + SaveState 三态渲染到 StatusBar
[ ] 11. 对话框: 删除确认 open_alert_dialog；Token open_dialog（Entity 在外部创建）
[ ] 12. 持久化: dirs::data_dir()/moji/{settings.json,layout.json}，原子写 + 版本号
[ ] 13. 主题/语言: Theme::change / set_locale + cx.refresh_windows()，并持久化
[ ] 14. 中文字体: 确认 CJK 字体存在；用主题字体，不写字面量 family
[ ] 15. 测试: 至少一条 #[gpui_kit::test] 覆盖「新建→编辑→保存」链路
[ ] 16. 打包: website/docs/packaging.md（macOS .app/Info.plist、Windows Inno Setup、Linux .deb）
```

最小参考顺序（照抄即可跑）：`examples/hello_world` → `examples/sidebar` → `examples/editor` → `examples/markdown` → `examples/dialog_overlay` → `crates/story/src/gallery.rs`。

## 14. 常见陷阱

### 14.1 Entity 借用/重入（最高频 panic）

- 同一 Entity 重入必 panic（`cannot update … while it is already being updated`）；不同 Entity 嵌套更新安全，但回环到 A 仍 panic（`skills/gpui-kit/references/gpui/entity.md:124-146`）。
- `cx.defer_in(window, cb)` 会在**持有该 Entity 锁**时执行 cb，里面再 `entity.update` 同样 panic；改用 cb 提供的 `&mut Self`（`skills/gpui-kit/references/gpui/entity-best-practices.md:28-64`）。
- 渲染期（`render_item`、table delegate、popover content）读外部 Entity 可能 panic；用 snapshot 字段（`:66-95`）。
- 闭包里用**内层** `cx`（`:131-140`）。

### 14.2 异步更新

- `this.update(cx, ..)` 返回 `Result`：view 已销毁时是 `Err`，当作正常取消，不要 `unwrap`（`website/docs/task.md:206-240`）。
- 跨 `await` 前把输入 clone 出来，不要持有 `&mut self`/`&self`（`:206-212`）。
- 只写 `cx.spawn(...);` 不保存句柄，语句结束即 drop → 任务取消；一次性工作 `.detach()`，长期/可取消工作存 `Task`（`:241-252`）。
- 结果可能晚于新请求到达：带 revision/请求 id，回来先校验（`:273-306`）。
- 不要 `while !ready {}` 忙等：占满 UI 线程且被等待的工作无法推进（`:309-316`）。

### 14.3 焦点

- `cx.focus_handle()` 只是句柄：不注册元素、不移动焦点；要 `.track_focus(&handle)`，进 Tab 序还要 `.tab_stop(true)`（`website/docs/focus.md:23-60`）。
- 句柄必须持久化在 Entity 里，每帧新建会导致焦点身份漂移。
- 打开窗口/弹层后设初始焦点用 `window.defer(cx, move |window, cx| handle.focus(window, cx))`（`crates/story/src/lib.rs:162-168`）；不要在 `render` 里无条件 focus。
- 被聚焦元素不再渲染时快捷键会失效；用 `cx.on_focus_lost` + `window.focus_lost_restore_target(cx)` 恢复（`website/docs/focus.md:150-180`）。
- `focus_trap` 只负责 Tab 循环，不负责 modal 生命周期（`:130-148`）。

### 14.4 中文 / CJK / IME

- **字体缺失会让 GPUI 直接 panic**（首个 layout 就崩）：`Font::fallbacks` 只在 family 加载后补缺字。Kit 会探测并替换默认等宽字体，但**应用/主题显式指定的 family 不会被替换**（`crates/component/src/theme/mono_font.rs:1-45`）。中文应用务必确认 `font_family` 在本机存在，或把字体 `include_bytes!` 打进包（打包需带 license，`website/docs/packaging.md:40-70`）。
- Windows 以本地化名称列字体，用英文名找中文族可能「看起来不存在」（`crates/component/src/theme/mono_font.rs:8-10`）。
- 流式淡入按词切分，CJK 无空格所以按**单字**推进（`crates/base/src/text/stream_fade.rs:488-543`）；CJK/拉丁混排换行有回归测试（`crates/base/src/input/editor/display_map/text_wrapper.rs:1347`、`:1413`），但仍需实机看断行。
- 双击选词把 CJK 字符视为词边界（`crates/base/src/text/selection.rs:11`）。
- IME：测试可用 `TestInput` 驱动 `EntityInputHandler` 的 commit/compose，但**候选窗、焦点路由、OS 级 IME 仍需真机验证**（`skills/gpui-kit/references/gpui/test.md:258-278`）。中文输入下 Enter/方向键不要与保存/移动动作冲突，编辑器区块加 `key_context("Editor")` 隔离。

### 14.5 性能

- 长列表/长文必须虚拟化或缓存：`uniform_list`、`VirtualList`、`Entity::cached`（§9、§3.4）。
- 不要每帧 clone 大集合：`Rc<Vec<Size>>` 之类共享句柄放 Entity 里（`website/base/virtual-list.md:54-70`）。
- 滚动区必须唯一 owner，可收缩 flex 子项加 `min_w_0`/`min_h_0`；`h_flex` 交叉轴默认居中、`v_flex` 默认拉伸，全高列要 `.items_stretch()` 或 `.h_full()`，否则列头会被裁掉（`website/docs/coding-guides.md:621-685`）。
- 不要在 `render` 里做网络/解析，用 `background_spawn`（`website/docs/coding-guides.md:939-950`）。
- 颜色/圆角一律 `cx.theme()` token，写死会让自定义主题崩坏（`website/docs/coding-guides.md:951-967`）。
- 用 `examples/fps_monitor` 的 FPS HUD 观察卡顿（Story 的 `ToggleFpsMonitor` 即它，`crates/story/src/lib.rs:1237-1246`）。

### 14.6 其他高频坑

- `open_dialog`/`open_sheet` 的 builder 会被重建：不要在 builder 里 `cx.new(...)`，否则输入状态每次丢（`crates/component/src/window_ext.rs:40-56`）。
- 菜单勾选态不是实时翻译/主题：主题或语言变化后要重建菜单（`crates/story/src/app_menus.rs:23-30`、`website/docs/i18n.md:110-140`）。
- 语言切换后要 `cx.notify()` 或 `cx.refresh_windows()`，locale 不在 GPUI 变化追踪里（`website/docs/i18n.md:110-140`）。
- 列表项 id 用领域 id，不要随机数/下标（`website/docs/coding-guides.md:951-967`）。

## 15. 附录 A：墨记 React → GPUI Kit 映射表

| React（`notes/src/...`） | GPUI Kit 范式 | 章节 |
| --- | --- | --- |
| `App.tsx` 根布局 | `v_flex` shell + `Sidebar`/`h_resizable`/`StatusBar` | §2 |
| `useNotes`（状态 + 保存） | `NotesStore` Entity + 防抖 Task + revision | §3、§5.3 |
| `api.ts` fetch + Bearer token | reqwest + `cx.set_http_client`；Token 存 0600 文件 | §5.4、§6.4 |
| `Sidebar.tsx`（列表/搜索/置顶） | `List` + `ListDelegate` + `.searchable(true)` | §9.1 |
| `Editor.tsx`（textarea） | `EditorState`/`Editor`（Markdown） | §8.2 |
| `Preview.tsx`（markdown-it） | `TextViewState` + `TextView` | §8.1 |
| `Toolbar.tsx`（模式/新建） | `TabBar` 或 Button 组 + Actions | §4、`examples/system_monitor/src/main.rs:553-568` |
| `ConfirmDialog.tsx` | `window.open_alert_dialog` | §7.2 |
| `ApiDialog.tsx`（Token） | `window.open_dialog` + 外部 `InputState` | §7.2 |
| localStorage token | 缺口：无 keychain → 0600 JSON / `keyring` | §6.4 |
| Express + SQLite | 保留 REST，或 `rusqlite` + `background_spawn` | §5.4、§6.4 |
| 自动保存 800ms | timer + 任务替换 + revision | §5.3 |

## 16. 附录 B：最佳参考文件（按优先级）

1. `crates/story/src/lib.rs` —— 真实桌面应用骨架：入口、Global、窗口、Dock 面板、命令面板、i18n、焦点。
2. `crates/story/src/gallery.rs` —— 应用外壳（Sidebar + 内容 + StatusBar + 搜索）。
3. `crates/story/src/themes.rs` —— 主题切换 + JSON 持久化 + 目录热加载。
4. `crates/story/src/app_menus.rs` —— 菜单/勾选态/语言切换/系统菜单。
5. `examples/dock/src/main.rs` —— 多面板 + 布局持久化 + 版本迁移。
6. `examples/editor/src/main.rs` —— 编辑器全配置 + resizable + 状态栏 + 文件对话框。
7. `examples/markdown/src/main.rs` —— Markdown 编辑/预览、搜索高亮、自定义插件。
8. `examples/system_monitor/src/main.rs` —— 定时任务 + 表格 + Tab + 状态栏 + 主题。
9. `examples/ai_recipes/` —— 可测试的最小应用结构（bootstrap/settings/tests）。
10. `crates/kit/tests/ui.rs` + `skills/gpui-kit/references/gpui/*.md` —— 测试与机制权威说明。

## 17. 附录 C：明确的缺口（移植会卡住的地方）

1. **无本地数据库层**：SQLite/ORM/迁移都不在 kit 内；REST 路线可绕过。
2. **无应用数据目录 helper**：示例直接写 `target/`；生产需 `dirs` + 原子写。
3. **无 keychain/凭据管理**：Token 只能落文件或引第三方 crate。
4. **无系统托盘**：需平台 crate。
5. **无自动更新**：`website/docs/auto-update.md` 建议引入 `self_update`，kit 无内置实现。
6. **无 OS 级 IME 测试**：只能真机手测（`docs/ACCESSIBILITY-UI-TESTING.md` 给 macOS 流程）。
7. **无「所见即所得」编辑器**：`Editor` 是源码 + 高亮，`TextView` 是只读渲染；墨记的「编辑/预览双栏」正好匹配，Typora 式 WYSIWYG 需自己基于 `editor_host`（`docs/ARCHITECTURE.md:379-420`）扩展。
8. **无图片粘贴/附件管线**：需自行实现剪贴板图片落盘 + Markdown 链接插入。