# gpui-kit 组件目录与关键 API

> 目标读者：把 React 版「墨记」（`/home/andy/work/github/notes`）移植成原生桌面应用的开发者。
> 基线：`/home/andy/work/github/gpui-kit`（只读），workspace 版本 `0.9.1`（`Cargo.toml:52-59`）。
> 约定：签名均从源码复制；`文件:行号` 指向 `crates/component/src/**` 或 `crates/base/src/**`。
> `crates/component` 是外观层（facade），行为实现多在 `crates/base`（`gpui-base`），组件层再导出。
> 本文只写**已存在**的 API；凡「墨记需要、gpui-kit 没有」的能力统一收进第 7 节「缺口」。
> 官网 `website/component/*.md` 与 `website/zh-CN/component/*.md` 仅作旁证，签名以源码为准。

---

## 0. 30 秒结论

| 结论 | 依据 |
| --- | --- |
| 组件覆盖度足够重做墨记 ~90% | 见第 8 节 |
| base/component 层无文件对话框组件，但 GPUI 核心原生提供（`cx.prompt_for_paths`） | `crates/kit/src/lib.rs:101` 再导出 `gpui::*`；`examples/markdown/src/main.rs:1380` 有真实调用；见 7.1 |
| 没有 `Toast` 组件，toast 由 `Notification` 提供 | `lib.rs:29-97` 无 `toast` 模块；`notification.rs:114` |
| 没有 `SearchInput` 组件 | 全仓无该类型（仅 `crates/shell/src/a11y.rs:58` 的 ARIA role 字符串） |
| Markdown 只有渲染，没有「编辑+预览」一体控件 | `TextView` 只读；编辑用 `Textarea`/`Editor`；见 3.5、7.4 |
| `Dock` 对单栏笔记应用偏重，替代是 `Sidebar` + `Resizable` | 见 3.8、7.9 |

---

## 1. 初始化与窗口骨架

`gpui_kit` 是统一门面；`gpui_kit::init` 调 `gpui_component::init`（`crates/kit/src/lib.rs:207-213`），后者依次初始化 theme / global_state / root / base / input / dock / list / notification / popover / menu / table / tooltip 等（`crates/component/src/lib.rs:131-153`）。

```rust
fn main() {
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);                    // 必须在任何组件之前
        gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| MyApp::new())           // open_window 自动包 Root
        }).expect("open window");
    });
}
```

- `Root` 是弹层宿主：`Root::new(view, window, cx)`（`crates/base/src/root.rs:175`）。自己 `cx.open_window` 时必须包；`gpui_kit::open_window` 已代劳（`crates/kit/src/lib.rs:181-196`）。骨架同 `examples/hello_world/src/main.rs:23-31`。
- 自绘标题栏用 `TitleBar::window_options()`（`title_bar.rs:84`）+ `TitleBar::title_bar_options()`（`:62`），见 `examples/dock/src/main.rs:438`、`examples/window_title/src/main.rs:49`；组件快捷键在 `init` 已绑定（如 List 的 up/down/enter/esc：`list/list.rs:36-49`）。

---

## 2. 组件全量目录（`crates/component/src/lib.rs`）

`crates/component/src/lib.rs` 共导出 **70 个 `pub mod`**：`global_state`（:10）加 :29-97 的 69 个。每行一个模块；「★」= 墨记优先，「☆」= 次要。

### 2.1 基础能力

| 模块 | lib.rs | 作用 |
| --- | --- | --- |
| `button` ★ | 36 | `Button`/`ButtonGroup`/`DropdownButton`/`Toggle` |
| `label` | 58 | 标签 `Label` |
| `link` | 59 | 超链接文本 |
| `kbd` ★ | 57 | 键帽 `Kbd`，可从 action 反查键位 |
| `separator` | 78 | 分隔线 |
| `marker` | 61 | 文本/图表标记 |
| `history` | 54 | 撤销/重做历史 `History` |
| `highlighter` | 53 | 代码高亮主题与语言注册 |
| `diff` ☆ | 47 | 文本 diff 渲染 |
| `text` ★ | 93 | `TextView`/`markdown()`/`html()`（实现在 base） |
| `theme` ★ | 94 | 全局主题、`ThemeMode`、`ThemeRegistry` |
| `global_state`（`pub use`） | 10, 101 | `GlobalState`：窗口级弹层/焦点状态 |

### 2.2 布局与容器

| 模块 | lib.rs | 作用 |
| --- | --- | --- |
| `accordion` ☆ | 29 | 折叠面板 |
| `collapsible` | 41 | 单个可折叠区域 |
| `carousel` | 37 | 轮播 |
| `grid_layout` | 51 | 网格拖拽布局 |
| `group_box` | 52 | 分组框（设置页常用） |
| `resizable` ★ | 74 | `h_resizable`/`v_resizable`/`resizable_panel` |
| `scroll` ★ | 75 | `ScrollableElement` trait 与 `Scrollbar` |
| `sidebar` ★ | 82 | 侧边栏 + 菜单树 + 折叠模式 |
| `dock` ★ | 48 | 可停靠工作区（tab group + split + 四边 dock） |
| `tab` ★ | 90 | `TabBar`/`Tab`（5 种视觉变体） |
| `toolbar` ☆ | 95 | 工具条与分组 |
| `status_bar` | 87 | 底部状态栏 |
| `description_list` ☆ | 45 | 键值对描述列表 |
| `list` ★ | 60 | 虚拟列表 + `ListDelegate` |
| `tree` ☆ | 97 | 树形控件 |
| `virtual_list`（`pub use`） | 122 | `v_virtual_list`/`h_virtual_list` 底层 |

### 2.3 表单输入

| 模块 | lib.rs | 作用 |
| --- | --- | --- |
| `input` ★ | 56 | `Input`/`Textarea`/`Editor`/`OtpInput`/`NumberInput` 及三种 State |
| `checkbox` ★ | 39 | 复选框 |
| `switch` ★ | 89 | 开关 |
| `radio` | 72 | 单选框 |
| `slider` | 84 | 滑块 |
| `rating` | 73 | 星级评分 |
| `select` ★ | 77 | 单选下拉（基于可搜索列表） |
| `combobox` ★ | 43 | 多选/搜索下拉 |
| `searchable_list` | 76 | select/combobox 复用的底座 |
| `color_picker` | 42 | 颜色选择器 |
| `form` ★ | 50 | `Form`/`Field` 表单布局 |
| `setting` ★ | 79 | `Settings`/`SettingPage`/`SettingGroup`/`SettingItem` |
| `questionnaire` | 71 | 问卷式表单 |
| `speech` | 85 | 语音输入/朗读 |

### 2.4 数据展示

| 模块 | lib.rs | 作用 |
| --- | --- | --- |
| `table` ★ | 91 | 表格 primitives + `TableState`/`DataTable` |
| `avatar` | 32 | 头像与头像组 |
| `badge` | 33 | 角标/计数点 |
| `tag` | 92 | 标签（多色、outline） |
| `pagination` | 67 | 分页器 |
| `chart` ☆ | 38 | 折线/柱状/饼/蜡烛图 |
| `plot` | 68 | 底层绘图原语 |
| `attachment` | 31 | 附件卡片（图片/文件） |

### 2.5 导航与窗口

| 模块 | lib.rs | 作用 |
| --- | --- | --- |
| `menu` ★ | 62 | `PopupMenu`/`PopupMenuItem`/`DropdownMenu`/`ContextMenu`/`AppMenuBar` |
| `native_menu` | 65 | 系统原生菜单 |
| `breadcrumb` | 34 | 面包屑 |
| `stepper` | 88 | 步骤条 |
| `command` ☆ | 44 | 命令面板（⌘K 风格） |
| `sheet` ☆ | 80 | 侧滑面板 |
| `window_border`/`window_ext`（`pub use`） | 123-124 | 无边框窗口圆角、`WindowExt`（dialog/notification/sheet） |

### 2.6 反馈与状态

| 模块 | lib.rs | 作用 |
| --- | --- | --- |
| `alert` ★ | 30 | 内联警告条（4 种语义色，可关闭） |
| `notification` ★ | 66 | 应用内 toast + 系统通知 |
| `dialog` ★ | 46 | `Dialog` + `AlertDialog` |
| `popover` ★ | 69 | 气泡浮层 |
| `tooltip` ★ | 96 | 悬停提示（含键位展示） |
| `hover_card` ☆ | 55 | 悬停卡片（富内容） |
| `empty` ★ | 49 | 空状态 |
| `skeleton` ★ | 83 | 骨架屏 |
| `spinner` ★ | 86 | 加载指示器 |
| `shimmer` ★ | 81 | 微光扫过效果 |
| `progress` ★ | 70 | 进度条/圆环 |
| `message` ☆ | 63 | 对话消息容器 |
| `message_scroller` ☆ | 64 | 消息滚动容器 |
| `bubble` ☆ | 35 | 气泡消息 |
| `clipboard` ★ | 40 | 复制到剪贴板，内置「已复制」反馈 |

### 2.7 富文本、图表与其他

- 富文本与代码：`text`（93）、`highlighter`（53）、`diff`（47）、`marker`（61），详见 2.1 与 3.5。
- 图表与可视化：`chart`（38，面积/柱/折线/饼/蜡烛）、`plot`（68，坐标轴与绘图原语）。
- 其他：`clipboard`（40，复制并显示「已复制」）、`icon`（`pub use icon::*`，109）、`index_path`（110，`IndexPath{section,row}`）、`sizing`（16，`Size`/`Sizable`/`StyleSized`）、`styled`（17，样式扩展 trait）、`time`（18，`calendar`/`date_picker`/`time_field`）、`inspector`（14，debug 检查器）、`component_traits`（8，`Disableable`/`Selectable`）。

---

## 3. 墨记优先组件精讲

### 3.1 Button / IconButton

```rust
// crates/component/src/button/button.rs
pub fn new(id: impl Into<ElementId>) -> Self                                  // :250
pub fn label(mut self, label: impl Into<SharedString>) -> Self                // :382
pub fn icon(mut self, icon: impl Into<ButtonIcon>) -> Self                    // :408
pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self            // :414
pub fn loading(mut self, loading: bool) -> Self                               // :454
pub fn compact(mut self) -> Self                                              // :460
pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self // :466
pub fn rounded(mut self, rounded: impl Into<ButtonRounded>) -> Self           // :349
pub fn toggled(mut self, toggled: bool) -> Self                               // :526
```

变体由 `ButtonVariants` trait 给（`button/button.rs:50-102`）：`primary()/secondary()/danger()/warning()/success()/info()/ghost()/link()/text()/custom()`，另有 `.outline()`（:343）。尺寸走 `Sizable`（`sizing.rs:190`）：`.with_size(Size::Small)`/`.small()`/`.large()`/`.xsmall()`。纯图标按钮没有独立类型，就是 `Button::new(id).icon(...).compact()`。

```rust
use gpui_kit::component::button::{Button, ButtonVariants as _};

Button::new("new-note").primary().label("新建笔记").icon(IconName::Plus)
    .tooltip("⌘ N")
    .on_click(cx.listener(|this, _, _, cx| this.create_note(cx)));
```

真实用法：`examples/sidebar/src/main.rs:63-70`（`.small().selected(...)`）、`crates/story/src/title_bar.rs:107-118`。相关：`ButtonGroup`（`button/button_group.rs:45`，`.multiple(bool)`:74）、`DropdownButton`（`button/dropdown_button.rs:46`，`.dropdown_menu(...)`:86）、`Toggle`/`ToggleGroup`（`button/toggle.rs`、`base/src/toggle_group.rs`）。

### 3.2 TextInput（单行 `Input`）

状态 `Entity<InputState>` 存文本/光标/选择，`Input` 只是渲染元素。

```rust
// 状态：crates/base/src/input/base/state.rs:12913
pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self
pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self   // :1092
pub fn default_value(mut self, value: impl Into<SharedString>) -> Self       // :1641
pub fn masked(mut self, masked: bool) -> Self                                // :12937
pub fn clean_on_escape(mut self) -> Self                                     // :1490
pub fn submit_on_enter(mut self, submit: bool) -> Self                       // :1504
pub fn value(&self) -> SharedString                                          // :1657
pub fn set_value(&mut self, value: impl Into<SharedString>, window, cx)      // :1289
pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>)             // :1740
// 元素：crates/component/src/input/input.rs
pub fn new(state: &Entity<InputState>) -> Self                               // :235
pub fn prefix(mut self, prefix: impl IntoElement) -> Self                     // :298
pub fn suffix(mut self, suffix: impl IntoElement) -> Self                     // :303
pub fn cleanable(mut self, cleanable: bool) -> Self                           // :339
pub fn content_type(mut self, content_type: InputContentType) -> Self         // :354
pub fn disabled(mut self, disabled: bool) -> Self                             // :368
pub fn readonly(mut self, readonly: bool) -> Self                             // :378
```

变更通知靠订阅事件，元素上没有 `on_change`：`InputEvent::{Change, PressEnter{secondary,shift}, Focus, Blur}`（`crates/base/src/input/base/state.rs:139-144`）。

```rust
let search = cx.new(|cx| InputState::new(window, cx).placeholder("搜索笔记…"));
let _sub = cx.subscribe(&search, |this, _, ev: &InputEvent, cx| {
    if matches!(ev, InputEvent::Change) { this.on_query(cx); }
});

Input::new(&search).prefix(Icon::new(IconName::Search).small()).cleanable(true)
```

真实用法：`crates/story/src/gallery.rs:55-58`、`empty_story.rs:34-45`、`input_story.rs:464-466`。**搜索框没有专用组件**：上面这组就是答案；`InputContentType` 提供 20+ 语义值（`input/content_type.rs:7`）。

### 3.3 Textarea（多行输入，墨记编辑器首选）

```rust
// 状态：crates/base/src/input/base/state.rs:13141
pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self
pub fn rows(mut self, rows: usize) -> Self                                    // :13158
pub fn auto_grow(mut self, min_rows: usize, max_rows: usize) -> Self          // :13192
pub fn set_auto_grow(&mut self, min_rows, max_rows, cx)                       // :13145
// 多行/代码编辑器共用（impl<M: MultiLineMode>，state.rs:13044）
pub fn searchable(mut self, searchable: bool) -> Self                         // :13075
pub fn scroll_bounce(mut self, scroll_bounce: bool) -> Self                   // :13052
pub fn soft_wrap(mut self, wrap: bool) -> Self                                // :13088
// 元素：crates/component/src/input/textarea.rs
pub fn new(state: &Entity<TextareaState>) -> Self                             // :70
pub fn h(mut self, height: impl Into<DefiniteLength>) -> Self                 // :92
pub fn bordered(mut self, bordered: bool) -> Self                             // :102
pub fn disabled(mut self, disabled: bool) -> Self                             // :107
pub fn readonly(mut self, readonly: bool) -> Self                             // :117
```

真实用法（`crates/story/src/stories/textarea_story.rs:78-84`）：

```rust
let textarea = cx.new(|cx| {
    TextareaState::new(window, cx).rows(10).placeholder("Enter text here...").searchable(true)
});
Textarea::new(&textarea).h_full().bordered(false)
```

### 3.4 Editor / EditorState（源码编辑器）

```rust
// crates/base/src/input/base/state.rs:13210
pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self     // 默认开行号/缩进线/搜索
pub fn language(mut self, language: impl Into<SharedString>) -> Self // :13220
pub fn folding(mut self, folding: bool) -> Self                      // :13245
// crates/component/src/input/editor.rs:40
pub fn new(state: &Entity<EditorState>) -> Self
pub fn h(mut self, height: impl Into<DefiniteLength>) -> Self         // :58
pub fn readonly(mut self, readonly: bool) -> Self                     // :83
```

官方定位「简单代码编辑/展示，不是全功能 IDE」（state.rs:13200-13208）。墨记若要做 Markdown 源码高亮，需 `language("markdown")` + tree-sitter feature + 语言注册（`highlighter` 模块），成本高于 `Textarea`。

### 3.5 Markdown / TextView（预览渲染，墨记核心）

实现已下沉到 `gpui-base`，`crates/component/src/text` 是兼容再导出 + 主题适配（`text/mod.rs:1-20`）。

```rust
// crates/base/src/text/text_view.rs
pub fn new(state: &Entity<TextViewState>) -> Self                                     // :286
pub fn markdown(id: impl Into<ElementId>, markdown: impl Into<SharedString>) -> Self  // :316
pub fn html(id: impl Into<ElementId>, html: impl Into<SharedString>) -> Self          // :346
pub fn selectable(mut self, selectable: bool) -> Self                                 // :419
pub fn selection_format(mut self, f: SelectionFormat) -> Self                          // :428
pub fn scrollable(mut self, scrollable: bool) -> Self                                  // :445
pub fn max_lines(mut self, max_lines: usize) -> Self                                   // :468
pub fn code_block_actions<F, E>(mut self, f: F) -> Self                                // :477
pub fn code_block_highlighter<F>(mut self, highlighter: F) -> Self                     // :492
pub fn on_link_click<F>(mut self, handler: F) -> Self                                  // :536
pub fn link_tooltip<F>(mut self, builder: F) -> Self                                   // :574
pub fn on_task_toggle<F>(mut self, handler: F) -> Self                                 // :590
pub fn markdown_extensions(mut self, extensions: MarkdownExtensions) -> Self           // :615
pub fn motion(mut self, motion: TextViewMotion) -> Self                                // :622
pub fn plugin<P>(self, plugin: P) -> Self                                              // :671
pub fn style(mut self, style: TextViewStyle) -> Self                                   // :413
pub fn markdown(source: impl Into<SharedString>) -> TextView  // crates/base/src/text/mod.rs:41
```

状态侧（`crates/base/src/text/state.rs`）：`markdown(text, cx)`:182、`html(text, cx)`:187、`set_text`:340、`push_str`:379（流式追加）、`is_clamped()`:330（是否被 `max_lines` 截断）、`selected_text()`:419、`set_range_highlights(...)`:686（搜索命中高亮）、`reveal_range(...)`:722。

GFM 默认开启：解析走 `ParseOptions::gfm()`（`crates/base/src/text/markdown_ext.rs:458`），表格/任务列表/删除线可用；`MarkdownExtensions` 还可开 frontmatter（:276）与 mdx（:286）。

```rust
let md = cx.new(|cx| TextViewState::markdown(&self.source, cx));

TextView::new(&md)
    .selectable(true)
    .scrollable(true)
    .max_lines(5)                 // 折叠预览；配合 state.is_clamped() 显示「展开」
    .on_task_toggle(cx.listener(|this, ev: &TaskToggleEvent, _, cx| { /* 勾选任务 */ }))
```

真实用法：`examples/stream-markdown/src/main.rs:26,127-130`（`push_str` + `stream_fade`）、`examples/markdown/src/main.rs:1444-1450`（插件 + 代码块操作）、`examples/text_max_lines/src/main.rs`（`max_lines` + `is_clamped` 完整范式）。样式 `TextViewStyle`（`crates/base/src/text/style.rs:14`，`from_theme`:77）由组件层按主题自动装配（`text/mod.rs:47-93`），一般无需手写。

### 3.6 List / ListDelegate（笔记列表核心）

```rust
// crates/component/src/list/list.rs
pub fn new(delegate: D, window: &mut Window, cx: &mut Context<Self>) -> Self  // :104
pub fn searchable(mut self, searchable: bool) -> Self                        // :135
pub fn selectable(mut self, selectable: bool) -> Self                        // :148
pub fn selected_index(&self) -> Option<IndexPath>                            // :206
pub fn set_selected_index(&mut self, ix, window, cx)                         // :196
pub fn set_query(&mut self, query: &str, window: &mut Window, cx)            // :227  ← 外部受控搜索
pub fn scroll_to_item(&mut self, ix: IndexPath, strategy, window, cx)        // :251
pub fn scroll_to_selected_item(&mut self, window, cx)                        // :275
pub fn focus(&mut self, window: &mut Window, cx: &mut App)                   // :168
pub fn new(state: &Entity<ListState<D>>) -> Self                             // :751
pub fn scrollbar_visible(mut self, visible: bool) -> Self                    // :760
pub fn scroll_bounce(mut self, enabled: bool) -> Self                        // :767
pub fn search_placeholder(mut self, placeholder: impl Into<SharedString>) -> Self // :773
```

`ListDelegate` 必实现的只有 4 项（`list/delegate.rs:10-60`），其余全有默认值（`sections_count`/`perform_search`/`render_section_header`/`render_section_footer`/`render_empty`/`render_initial`/`loading`/`render_loading`/`confirm`/`cancel`/`has_more`/`load_more`）：

```rust
pub trait ListDelegate: Sized + 'static {
    type Item: Selectable + IntoElement;
    fn items_count(&self, section: usize, cx: &App) -> usize;
    fn render_item(&mut self, ix: IndexPath, window: &mut Window,
                   cx: &mut Context<ListState<Self>>) -> Option<Self::Item>;
    fn set_selected_index(&mut self, ix: Option<IndexPath>, window: &mut Window,
                          cx: &mut Context<ListState<Self>>);
}
```

关键约束（原文）：「NOTE: Every item should have same height.」（`list/delegate.rs:41`）。墨记的「标题+摘要两行」必须固定行高，否则虚拟列表测量错位。列表项基座 `ListItem`（`list/list_item.rs:27,46`）：`.selected(bool)`:79、`.disabled(bool)`:99、`.suffix(...)`:105、`.on_click(...)`:116、`.separator()`:67。

```rust
impl ListDelegate for NotesDelegate {
    type Item = NoteListItem;
    fn items_count(&self, _s: usize, _cx: &App) -> usize { self.notes.len() }
    fn render_item(&mut self, ix: IndexPath, _w: &mut Window,
                   cx: &mut Context<ListState<Self>>) -> Option<Self::Item> {
        let note = self.notes.get(ix.row)?;
        Some(NoteListItem::new(ix, note.clone()).selected(Some(ix) == self.selected))
    }
    fn set_selected_index(&mut self, ix: Option<IndexPath>, _w: &mut Window,
                          cx: &mut Context<ListState<Self>>) {
        self.selected = ix;
        cx.notify();
    }
}
let state = cx.new(|cx| ListState::new(NotesDelegate::default(), window, cx));
List::new(&state).h_full()
```

事件：`ListEvent::{Select(IndexPath), Confirm(IndexPath), Cancel}`（`list/list.rs:46-53`）；完整实现参考 `crates/story/src/stories/list_story.rs:341-380`。

### 3.7 Sidebar

```rust
// crates/component/src/sidebar/mod.rs
pub enum SidebarCollapsible { None, Icon, Offcanvas }                        // :50
pub fn new(id: impl Into<ElementId>) -> Self                                 // :250
pub fn side(mut self, side: Side) -> Self                                    // :266
pub fn collapsible(mut self, c: impl Into<SidebarCollapsible>) -> Self       // :276
pub fn collapsed(mut self, collapsed: bool) -> Self                          // :282
pub fn header(mut self, header: impl IntoElement) -> Self                    // :288
pub fn footer(mut self, footer: impl IntoElement) -> Self                    // :294
pub fn child(mut self, child: E) -> Self                                     // :300
pub fn children(mut self, children: impl IntoIterator<Item = E>) -> Self     // :306
// sidebar/menu.rs
SidebarMenu::new() // :29      SidebarMenuItem::new(label) // :115
  .icon(Icon) :136   .active(bool) :156   .on_click(...) :162
  .default_open(bool) :179   .children([...]) :204   .suffix(...) :210
SidebarGroup::new(label) // group.rs:18      SidebarToggleButton::new() // :323
```

真实用法：`examples/sidebar/src/main.rs:28-40`（菜单树）、`:88-131`（`Sidebar::new(...).w(px(240.)).header(...).child(SidebarGroup...).footer(...)`）。墨记侧栏 1:1 映射：品牌头 → `SidebarHeader`；新建/搜索 → 自定义 `child`（Sidebar 不提供搜索框）；笔记列表 → 直接放 `List`；底部 API 设置 → `SidebarFooter`。

### 3.8 Dock / DockArea

组件层只负责外观；布局/拖拽/持久化在 `gpui_base::dock`（`crates/component/src/dock/mod.rs:1-30`）。推荐入口 `dock_area(id, version, window, cx) -> (Entity<DockArea>, Rc<DockSkin>)`（`dock/mod.rs:196`）：

```rust
use gpui_kit::component::dock::{DockLayout, DockPlacement, DockSkin, panel_handle};

let (area, skin) = DockSkin::dock_area("moji", Some(1), window, cx);
let center = DockLayout::tabs()                       // base/src/dock/layout/builder.rs:51
    .panel_view(panel_handle(EditorPanel::new(window, cx)), cx);   // :101

area.update(cx, |area, cx| {
    area.set_center(DockLayout::h_split().child(center, None), window, cx);      // dock_area.rs:232
    area.set_dock(DockPlacement::Left, DockLayout::v_split().child(sb, None), window, cx); // :246
    area.set_dock_size(DockPlacement::Left, px(280.), window, cx);              // :348
});
```

`DockLayout`：`h_split()`:41、`v_split()`:46、`tabs()`:51、`.panel_view()`:101（`base/src/dock/layout/builder.rs`）。`DockArea`（`base/src/dock/dock_area.rs`）：`toggle_dock`:301、`remove_dock`:271、`add_panel`:371、`remove_panel`:469、`select_panel`:563、`set_locked`:217、`set_zoomed_in`:727、`load`:817、`dump`:895。面板实现两个 trait：行为侧 `gpui_base::dock::Panel`（`base/src/dock/panel.rs:21`，必须 `panel_name`），外观侧 `component::dock::Panel`（`dock/panel.rs:71`，`title()`/`toolbar_buttons()`/`dropdown_menu()` 全有默认值）。完整示例：布局见 `examples/dock/src/main.rs:264-330`，Panel 实现见 `crates/story/src/lib.rs:781`（BasePanel）与 `:826`（Panel）。

**对墨记的判断**：Dock 的价值是「多面板 + 用户拖拽 + 布局持久化」。墨记只有列表/编辑/预览三块且分割固定，用 `Sidebar` + `Resizable` 更轻；只有当你要让用户自由拖拽/关闭面板、或未来接多文档 tab 时才值得上 Dock。

### 3.9 TabBar / Tab

```rust
// crates/component/src/tab/tab_bar.rs
pub fn new(id: impl Into<ElementId>) -> Self             // :68
pub fn pill(mut self) -> Self                             // :95
pub fn segmented(mut self) -> Self                        // :107
pub fn underline(mut self) -> Self                        // :113
pub fn menu(mut self, menu: bool) -> Self                 // :125  ← 溢出菜单
pub fn max_width(mut self, width: impl Into<Pixels>) -> Self // :133
pub fn selected_index(mut self, index: usize) -> Self     // :173
pub fn on_click<F>(mut self, on_click: F) -> Self         // :187
// crates/component/src/tab/tab.rs
Tab::new().label("Account").icon(...).disabled(true)      // :625, :630, :646, :700
```

真实用法：`crates/story/src/stories/tabs_story.rs:165-200`。墨记「编辑/分栏/预览」三态用 `TabBar` + `segmented()`（或 `pill()`，见 `tabs_story.rs:237-240`）最省事。

### 3.10 TitleBar

```rust
// crates/component/src/title_bar.rs
pub const TITLE_BAR_HEIGHT: Pixels = px(34.);             // :18
pub fn new() -> Self                                       // :53
pub fn title_bar_options() -> TitlebarOptions              // :62
pub fn window_options() -> WindowOptions                   // :84
pub fn on_close_window(self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self // :98
```

`TitleBar` 是 `IntoElement`，`.child(...)` 摆左右内容即可；示例 `crates/story/src/title_bar.rs:72-118`。不需要自绘时直接用系统标题栏。

### 3.11 Dialog / AlertDialog

```rust
// crates/component/src/dialog/dialog.rs
pub fn new(cx: &mut App) -> Self                                     // :366
pub fn trigger(mut self, trigger: impl IntoElement) -> Self          // :390
pub fn content<F>(mut self, builder: F) -> Self                      // :396
pub fn title(mut self, title: impl IntoElement) -> Self              // :405
pub fn footer(mut self, footer: impl IntoElement) -> Self            // :424
pub fn on_ok(...) / on_cancel(...) / on_close(...)                   // :465 / :476 / :454
pub fn button_props(mut self, props: DialogButtonProps) -> Self      // :440
pub fn close_button(mut self, v: bool) -> Self                       // :485
pub fn overlay_closable(mut self, v: bool) -> Self                   // :536
pub fn entrance(mut self, e: DialogEntrance) -> Self                 // :552
pub fn w(mut self, width: impl Into<Pixels>) -> Self                 // :508
// 命令式：crates/component/src/window_ext.rs
fn open_dialog(cx, build) :75   fn open_alert_dialog(cx, build) :101   fn close_dialog(cx) :112
// crates/component/src/dialog/alert_dialog.rs
pub fn new(cx: &mut App) -> Self :81     pub fn confirm(mut self) -> Self :97  ← 危险风格
pub fn icon(...) :162   pub fn title(...) :170   pub fn description(...) :178
pub fn ok_text(...) :211   pub fn ok_variant(ButtonVariant) :217   pub fn cancel_text(...) :223
pub fn show_cancel(bool) :241   pub fn on_ok(...) :304   pub fn on_cancel(...) :315  ← 返回 bool
```

```rust
window.open_alert_dialog(cx, |alert, _, cx| {
    alert.icon(Icon::new(IconName::Info).text_color(cx.theme().danger))
        .title("删除笔记").description("删除后无法恢复，确定继续？")
        .confirm().ok_text("删除").ok_variant(ButtonVariant::Danger)
        .on_ok(|_, window, cx| { /* 执行删除 */ true })
});
```

真实用法：`crates/story/src/stories/alert_dialog_story.rs:60-74`、`dialog_story.rs:157-200`。

### 3.12 Notification（toast）

```rust
// crates/component/src/notification.rs
pub fn info(message: impl Into<SharedString>) -> Self      // :203
pub fn success(message: impl Into<SharedString>) -> Self   // :210
pub fn warning(message: impl Into<SharedString>) -> Self   // :217
pub fn error(message: impl Into<SharedString>) -> Self     // :224
pub fn title(...) :250   pub fn placement(Anchor) :273   pub fn delivery(...) :297
pub fn autohide(bool) :321   pub fn on_click(...) :327   pub fn on_close(...) :339
pub fn action(...) :347   pub fn id1<T: Sized + 'static>(ElementId) :242  ← 同 key 去重
// 推送：crates/component/src/window_ext.rs:118
fn push_notification(&mut self, note: impl Into<Notification>, cx: &mut App);
```

```rust
window.push_notification(Notification::success("已保存").title("墨记"), cx);
```

内容支持 Markdown（`notification_story.rs:15-20`）；全局位置/宽度/条数在 `Theme.notification`（`NotificationSettings`，`notification.rs:546`；默认右上、382px、最多 10 条）；系统通知走 `NotificationDelivery::{InApp, System, InAppAndSystem}`（`notification.rs:60-80`）。

### 3.13 Select / Combobox

```rust
// crates/component/src/select.rs
SelectState::new(delegate: D, selected_index: Option<IndexPath>, window, cx)  // :155
  .searchable(bool) :307   .set_items(items, window, cx) :361   .selected_value() :401
Select::new(state: &Entity<SelectState<D>>)                                   // :682
  .placeholder(...) :710   .cleanable(true) :739   .search_placeholder(...) :745
// crates/component/src/combobox.rs
ComboboxState::new(...) :146   .multiple(bool) :297   .searchable(bool) :303
Combobox::new(state) // :789
```

两者都基于 `SearchableListDelegate`（`searchable_list/delegate.rs:54`）。只有几项设置用 `Select` 足够；多选标签才用 `Combobox`。例：`select_story.rs`、`combobox_story.rs`、`dialog_story.rs:126-136`。

### 3.14 Menu

```rust
// crates/component/src/menu/popup_menu.rs
PopupMenu::new() :288
  .menu(label, Box<dyn Action>) :483   .menu_with_icon(...) :561   .menu_with_check(...) :583
  .separator() :700   .submenu(label, entity) :714   .item(PopupMenuItem) :748
  .min_w / max_w / max_h / scrollable(...) :445 / :452 / :459 / :465
PopupMenuItem::new(label) :77   .icon(...) :132   .action(...) :151   .disabled(...) :167
  .checked(...) :186   .on_click(...) :202
PopupMenuItem::separator() :119   PopupMenuItem::label(...) :125
```

挂到按钮：`DropdownMenu` trait（`menu/dropdown_menu.rs:12`）；右键菜单：`ContextMenuExt`（`menu/context_menu.rs:17`）；应用菜单栏：`menu::AppMenuBar`（`crates/story/src/app_menus.rs`）。真实用法：`examples/dock/src/main.rs:121-131`。

### 3.15 Tooltip / HoverCard / Popover

```rust
// crates/component/src/tooltip.rs
Tooltip::new(text: impl Into<Text>) :48        Tooltip::element(builder: F) :58  ← 自定义内容
  .action(&dyn Action, Option<&str>) :74  ← 自动显示键位   .key_binding(Option<Kbd>) :80
  .build(&mut Window, &mut App) -> AnyView :86
// crates/component/src/popover.rs
Popover::new(id: impl Into<ElementId>) :136
  .anchor(...) :162   .offset(Pixels) :169   .arrow(bool) :177   .trigger(T) :189
  .default_open(bool) :205   .open(bool) :215   .on_open_change(...) :225
  .content(builder) :253   .appearance(bool) :270
// crates/component/src/hover_card.rs
HoverCard::new(id: impl Into<ElementId>) // :42
```

挂到任意 stateful 元素的 `.tooltip(|window, cx| AnyView)` 由 GPUI 本体（`gpui-pre`，本仓外）提供；内容用 `Tooltip` 构造。范式 `crates/story/src/stories/tooltip_story.rs:183-189`：

```rust
div().id("tooltip-2").child("Hover me")
    .tooltip(|window, cx| {
        Tooltip::new("默认样式 tooltip").action(&MyAction, Some("Ctx")).build(window, cx)
    })
```

多数控件已内建 `.tooltip(...)`：`Button`（`button.rs:414`）、`Switch`（`switch.rs:111`）、`Checkbox`（`checkbox.rs:66`）、`Toggle`（`toggle.rs:73`）、`Clipboard`（`clipboard.rs:58`）。

### 3.16 Scrollable

```rust
// crates/component/src/scroll/scrollable.rs
pub trait ScrollableElement: InteractiveElement + Styled + ParentElement + Element {  // :16
    fn scrollbar<H: ScrollbarHandle + Clone>(self, h: &H, axis: impl Into<ScrollbarAxis>) -> Self; // :22
    fn overflow_scrollbar(self) -> Scrollable<Self>;    // :51
    fn overflow_x_scrollbar(self) -> Scrollable<Self>;  // :53
    fn overflow_y_scrollbar(self) -> Scrollable<Self>;  // :60
}
```

```rust
use gpui_kit::component::scroll::ScrollableElement as _;
div().id("list").overflow_y_scrollbar().child(items)   // 带主题滚动条
```

底层 `Scrollable<E>`（:67）：`.id(...)`:92、`.scroll_bounce(bool)`:99。`Scrollbar`/`ScrollbarMode`/`ScrollbarAxis` 从 `scroll/mod.rs:5-8` 再导出；全局行为在 `Theme::set_scrollbar_mode`（`theme/mod.rs:396`）。

### 3.17 Resizable

```rust
// crates/component/src/resizable.rs
pub fn h_resizable(id: impl Into<ElementId>) -> ResizablePanelGroup   // :29
pub fn v_resizable(id: impl Into<ElementId>) -> ResizablePanelGroup   // :34
pub fn resize_handle<T, E>(id, axis) -> ResizeHandle<T, E>            // :42  ← 独立分隔条
pub fn resizable_panel() -> ResizablePanel                            // base/resizable/mod.rs:29
// crates/base/src/resizable/panel.rs
pub fn visible(bool) :276   pub fn size(impl Into<Pixels>) :282
pub fn size_range(Range<Pixels>) :290   pub fn fixed() :302
// group：new(id) :40  .with_state(&Entity<ResizableState>) :64  .on_resize(...) :108
// ResizableState：sizes() :58  resize_panel :71  reset_panel :257
```

真实用法 `crates/story/src/stories/resizable_story.rs:73-95`：

```rust
v_resizable("outer")
    .on_resize(|state, _, cx| println!("{:?}", state.read(cx).sizes()))
    .child(resizable_panel().size(px(240.)).size_range(px(180.)..px(420.)).child(sidebar))
    .child(resizable_panel().child(editor))
```

### 3.18 Table / DataTable

- `Table` primitives（`table/table.rs`）：`Table::new()`:51、`TableHeader::new()`:169、`TableBody::new()`:241、`TableRow::new()`:384、`TableHead::new()`:476（`.col_span`/`.text_center`/`.text_right`）、`TableCell::new()`:569、`TableCaption::new()`:660。适合静态小表。
- `DataTable`+`TableState`+`TableDelegate`（`table/data_table.rs:101`、`table/state.rs:215`、`table/delegate.rs:16`）：虚拟滚动、列宽拖拽、排序、固定列、选择。

```rust
// crates/component/src/table/state.rs
pub fn new(delegate: D, window: &mut Window, cx: &mut Context<Self>) -> Self  // :313
pub fn col_resizable(bool) :377   pub fn sortable(bool) :383
pub fn row_selectable(bool) :389  pub fn loop_selection(bool) :365
// crates/component/src/table/data_table.rs
DataTable::new(&state) // :113   .stripe(true) :129   .bordered(true) :143
```

`TableDelegate` 必实现 `columns_count`/`rows_count`/`column(col_ix) -> Column`，再按需覆写 `render_tr`/`render_td`/`perform_sort`（`table/delegate.rs:16-120`）。用法：`data_table_story.rs:1068,1664`。**墨记不需要 DataTable**，只有做「全部笔记表格视图」才用。

### 3.19 Empty / Skeleton / Spinner / Progress / Shimmer

```rust
// crates/component/src/empty.rs
Empty::new() :23   .header(EmptyHeader) :33   .content(EmptyContent) :39
EmptyHeader::new() :98  .media(EmptyMedia) :108  .title(...) :114  .description(...) :120
EmptyMedia::new().with_variant(EmptyMediaVariant::Icon) :175, :184, :157
EmptyTitle::new() :238   EmptyDescription::new() :286   EmptyContent::new() :335
// skeleton.rs: Skeleton::new() :17  .secondary() :25
// spinner.rs: Spinner::new() :20  .icon(Icon) :35  .color(Hsla) :41  .ease(fn) :47
// progress/progress.rs: Progress::new(id) :27  .value(f32) :57  .loading(bool) :43  .color(Hsla) :49
// progress/progress_circle.rs: ProgressCircle::new(id) :30  .value :61  .loading :47
// shimmer.rs: ShimmerStyle::new() :63  .duration :70  .highlight_color :76  .spread :87
```

墨记：列表首载用 `Skeleton`（List 默认 loading 就是内置 Skeleton，`list/delegate.rs:100-108`），保存中用 `Spinner`；「还没有笔记」用 `Empty`（范式 `empty_story.rs`）。

### 3.20 Kbd / Switch / Checkbox

```rust
Kbd::new(stroke: Keystroke) :33     Kbd::format(key: &Keystroke) -> String :107
Kbd::binding_for_action(action, context: Option<&str>, window) -> Option<Self> :60
Kbd::global_binding_for_action(action: &dyn Action, window: &Window) -> Option<Self> :92
// switch.rs
Switch::new(id) :37   .checked(bool) :58   .label(impl Into<Text>) :64
  .on_click(Fn(&bool, &mut Window, &mut App)) :82   .on_change(...) :95
  .tooltip("...") :111   .color(Hsla) :105
// checkbox.rs
Checkbox::new(id) :39   .checked(bool) :96   .label(...) :80   .on_click(...) :102   .on_change(...) :112
```

`Tooltip::action(...)` 会自动带出键位（`tooltip.rs:74`）。单选框 `Radio`（`radio.rs`）+ `RadioGroup`（`base/src/radio_group.rs`）。

### 3.21 Icon

```rust
// crates/component/src/icon.rs
pub struct Icon :115    pub fn new(icon: impl Into<Icon>) -> Self :136
pub fn path(SharedString) :148   pub fn data(&[u8]) :167   pub fn rotate(Radians) :201
Icon::transform(...) :189        Icon::empty() :194
Icon::new(IconName::Search).small().text_color(cx.theme().muted_foreground)
```

`Icon` 与 `IconName` 都实现 `RenderOnce`，可直接 `.child(IconName::Plus)`。运行时换图标集：`set_icon_resolver`（:92）。

### 3.22 Setting / Form

```rust
// form/form.rs
Form::new() :30   Form::horizontal() :40   Form::vertical() :45
  .layout(Axis) :52   .label_layout(Axis) :60   .label_width(Pixels) :66
  .label_text_size(Rems) :72   .columns(usize) :101
  .child(Field) :78   .children([...]) :84   .footer(el) :93
Field::new() // form/field.rs:101  .label(...) :120  .description(...) :148
  .required(bool) :177  .col_span(u16) :212  .col_start/col_end :218/:224
// form/mod.rs:8 v_form()、:13 h_form()、:18 field()
// setting/settings.rs
Settings::new(id) :49  .page(SettingPage) :76  .sidebar_width(Pixels) :64
  .sidebar_size_range(Range<Pixels>) :70  .default_selected_index(SelectIndex) :102
// setting/page.rs: SettingPage::new(title) :35  .icon(Icon) :69  .title_suffix(...) :57
// setting/group.rs: SettingGroup::new() :36  .title(...) :48  .description(...) :54  .items([...]) :95
// setting/item.rs: SettingItem::new(title, field) :47  .description(...) :143  .disabled :132  .keywords :112
```

真实用法 `crates/story/src/stories/settings_story.rs:138-260`。墨记的「API 设置对话框」用 `Form`/`Field` + `Input` 即可，设置项多了再升格 `Settings`。

### 3.23 其他常用小组件速查

| 组件 | 关键 API（文件:行） |
| --- | --- |
| `Tag` | `Tag::new()`（tag.rs:134）、`primary()/secondary()/danger()/success()/warning()/info()`（:146-171）、`.outline()`（:196）、`.rounded_full()`（:208） |
| `Badge` | `Badge::new()`（badge.rs:44）、`.dot()`（:57）、`.count(usize)`（:65）、`.max(usize)`（:77）、`.icon(...)`（:71） |
| `Avatar` | `Avatar::new()`（avatar/avatar.rs:28）、`.src(ImageSource)`（:41）、`.name(...)`（:47）、`.placeholder(Icon)`（:57）；`AvatarGroup::new().limit(n)`（avatar_group.rs:22,46） |
| `Alert` | `Alert::info/success/warning/error(id, msg)`（alert.rs:91-112）、`.title(...)`（:131）、`.banner()`（:140）、`.visible(bool)`（:146）、`.on_close(...)`（:152） |
| `Message`/`Bubble` | `Message::new().alignment(...).avatar(...).header(...).content(...)`（message.rs:92-161）、`Bubble::new().with_variant(...)`（bubble.rs:56,73） |
| `Pagination` | `Pagination::new(id).current_page(n).total_pages(n).on_click(...).compact()`（pagination.rs:56,73,79,101,109） |
| `Breadcrumb` | `BreadcrumbItem::new(label)`（breadcrumb.rs:32）、`Breadcrumb::new().child(...)`（:120,128） |
| `Stepper` | `Stepper::new(id).vertical().selected_index(n).items([...])`（stepper/stepper.rs:30,57,63,75） |
| `Tree` | `Tree::new(&Entity<TreeState>, render_item)`（tree.rs:42）；`TreeState::new(cx)`（base/src/tree.rs:205） |
| `Clipboard` | `Clipboard::new(id).value(v).on_copied(...)`（clipboard.rs:37,81,98），内置「已复制」反馈 |
| `ColorPicker` | `ColorPicker::new(&Entity<ColorPickerState>)`（color_picker.rs:73）、`.featured_colors(vec)`（:93）；`ColorSelect`（:546） |
| `Sheet` | `WindowExt::open_sheet(cx, build)`（window_ext.rs:20）、`open_sheet_at(placement, ...)`（:30） |
| `Command`/`Diff` | `component/src/command/*`、`component/src/diff/*`，示例 `command_story.rs`、`diff_story.rs` |

---

## 4. 主题、样式与动效

### 4.1 Theme 与 ActiveTheme

```rust
// crates/component/src/theme/mod.rs
pub fn init(cx: &mut App) :36                    // ← 默认 Light
pub trait ActiveTheme { fn theme(&self) -> &Theme; } :44
pub struct Theme { ... } :162
pub fn global(cx: &App) -> &Theme :259           pub fn global_mut(cx: &mut App) -> &mut Theme :271
pub fn update<R>(cx: &mut App, edit: impl FnOnce(&mut Theme) -> R) -> R :308  // ← 推荐写入口
pub fn change(mode: impl Into<ThemeMode>, _window, cx: &mut App) :408
pub fn sync_base(cx: &mut App) :491              pub fn set_scrollbar_mode(mode, cx) :396
```

`Theme` 实现 `Deref<Target = ThemeColor>`（`theme/mod.rs:240-246`），所以 `cx.theme().primary` 直接落到 `ThemeColor` 字段——这就是全仓 `cx.theme().background/.foreground/.border/.muted/.accent` 的来源（导入 `ActiveTheme as _` 即可）。写主题优先 `Theme::update`：它同时刷新 `theme.tokens`、base 投影和所有窗口；直接 `global_mut` 只改字段，滚动条等 base 侧样式需再 `sync_base`（`theme/mod.rs:262-300` 注释原文）。

### 4.2 ThemeMode 与运行时切换

```rust
pub enum ThemeMode { Light, Dark }                                        // theme/mod.rs:835
impl ThemeMode { pub fn is_dark(&self) -> bool /* :850 */; pub fn name(&self) -> &'static str /* :856 */ }
impl From<WindowAppearance> for ThemeMode                                 // :864  ← 跟随系统
```

真实切换（`crates/story/src/themes.rs:148-151`）：

```rust
cx.on_action(|switch: &SwitchThemeMode, cx| {
    Theme::change(switch.0, None, cx);   // switch.0: ThemeMode
    cx.refresh_windows();
});
```

跟随系统：`Theme::sync_system_appearance(window, cx)`（`theme/mod.rs:374`）。主题名：`cx.theme().theme_name()`。

### 4.3 令牌（tokens）

两套并存，区别重要：

1. **遗留 `ThemeColor`**（`theme/theme_color.rs:63-345`）：约 140 个扁平语义色，如 `foreground`:167、`muted`:197、`muted_foreground`:199、`primary`:205、`border`:71、`background`:69、`sidebar`:233、`sidebar_foreground`:241、`tab_bar`:271、`table_head`:285、`skeleton`:247、`overlay`:313、`red/green/blue/yellow/magenta/cyan`:322-345。`Theme` 顶层另有 `radius`:200、`radius_lg`:202、`window_radius`:204、`shadow`:205、`focus_ring`:214、`font_family`:181、`font_size`:183、`mono_font_family`:196、`scrollbar_mode`:218（`theme/mod.rs`）。
2. **语义令牌 `tokens`**（`crates/base/src/theme_tokens.rs`）：`ColorTokens`:22（`background/foreground/surface/primary/secondary/muted/accent/destructive/border/input/ring/selection`）、`RadiusTokens`:112（`none/sm/md/lg/xl/full`）、`SpacingTokens`:136（`xxs/xs/sm/md/lg/xl/xxl`）、`TypographyTokens`:177（`sans/mono/xs/sm/md/lg/xl/mono_md`）、`ShadowTokens`:205（`sm/md/lg`）。读法 `cx.theme().semantic_tokens()` 或 `cx.theme().tokens.colors.primary`。

官方注释明确「新的应用自有表现应使用 `semantic_tokens`，而不是扩展遗留 `tokens`」（`theme/mod.rs:167-173`）。圆角必须从主题取（`docs/STYLING-AND-MOTION.md:156-187`）：`cx.theme().radius`、`radius_lg`、`radius_full()` 或 `ThemeStyled::rounded_full_style(cx)`（`styled.rs:164`）。

### 4.4 自定义主题 JSON 与 ThemeRegistry

主题 JSON 在仓库 `themes/` 下（20+ 内置：`ayu.json`、`catppuccin.json`、`gruvbox.json`…）。

```rust
// crates/component/src/theme/registry.rs
pub fn global(cx: &App) -> &Self :86
pub fn watch_dir(themes_dir: PathBuf, cx: &mut App, on_load: F) -> Result<()> :98
pub fn themes(&self) -> &HashMap<SharedString, Rc<ThemeConfig>> :121
pub fn sorted_themes(&self) -> Vec<&Rc<ThemeConfig>> :126
pub fn load_themes_from_str(&mut self, content: &str) -> anyhow::Result<()> :151
```

```rust
if let Err(err) = ThemeRegistry::watch_dir(PathBuf::from("./themes"), cx, move |cx| {
    if let Some(theme) = ThemeRegistry::global(cx).themes().get("Ayu Light") { /* apply */ }
}) { tracing::error!("{err}") }
```
JSON 的 `colors` 支持纯色 `"#4F46E5"`，也支持两段线性渐变 `"linear-gradient(135deg, #4F46E5, #06B6D4)"`（`website/component/theme.md:22-40`）。

### 4.5 样式辅助 trait 速查

| trait / 函数 | 位置 | 用途 |
| --- | --- | --- |
| `StyledExt` | `base/src/styled.rs:78` | `.refine_style(&StyleRefinement)`、`.h_flex()`:105、`.v_flex()`:113、`.paddings(Edges)`:117、`.margins(Edges)`:128、`.corner_radii(Corners)`:197、`.debug_red()` 等调试色 |
| `h_flex()` / `v_flex()` | `base/src/styled.rs:38` / `:46` | 独立函数形式 |
| `ThemeStyled` | `component/src/styled.rs:129` | `.focus_ring_style(window, cx)`:146、`.popover_style(cx)`:155、`.rounded_full_style(cx)`:164 |
| `Sizable` | `component/src/sizing.rs:190` | `.with_size(Size)`、`.xsmall()/.small()/.large()` |
| `StyleSized` | `component/src/sizing.rs:225` | `.input_size(Size)`、`.list_px(Size)`、`.table_cell_size(Size)`、`.button_text_size(Size)` |
| `ScrollableElement` | `component/src/scroll/scrollable.rs:16` | `.overflow_y_scrollbar()`、`.scrollbar(handle, axis)` |
| `LogicalStyledExt` | `base/src/layout_direction.rs`（`lib.rs:104`） | RTL 安全的逻辑边距 |
| `ElementExt` | `component/src/element_ext.rs:14` | `.on_prepaint(...)`、`.text_selection_scope(...)` |
| `InteractiveElementExt` | `base/src/event.rs`（`lib.rs:104`） | 指针/拖拽扩展 |
| `Size` | `component/src/sizing.rs:6` | `XSmall/Small/Medium/Large/Size(Pixels)`，`from_str`:45、`table_row_height()`:57 |
| `Disableable` / `Selectable` | `component/src/component_traits.rs` | 统一 `.disabled(bool)` / `.selected(bool)` |

### 4.6 动效（`docs/STYLING-AND-MOTION.md`）

- 普通语义控件**默认没有**淡入/滑入动画，动效属于应用层（`:189-193`）。
- base 两个原语：`transition(id, target, Transition::new(Duration), window, cx)` 与 `spring(id, target, Spring::new(Duration).with_damping(..), window, cx)`（`:195-260`），都按 key 保留状态并尊重「减少动效」系统偏好。
- 预置模块 `crates/base/src/motion/`：`easing.rs`、`keyframes.rs`、`sequence.rs`、`stagger.rs`、`timing.rs`、`presence.rs`、`reveal.rs`；动画类型从 `gpui_base::animation` 再导出（`lib.rs:103`）。
- 组件自带开关：`TextView::motion(TextViewMotion)`（`text_view.rs:622`，流式淡入）、`ScrollbarMotion`、Notification 过渡时长（`notification.rs:40-42`）；`Theme.motion: MotionTokens`（`theme/mod.rs:228`）。

---

## 5. i18n

- 组件用 `rust-i18n`：`rust_i18n::i18n!("locales", fallback = "en")`（`crates/component/src/lib.rs:126`）。
- 语言文件 `crates/component/locales/ui.yml`（884 行键值；含 `en`/`zh-CN`/`zh-TW`/`zh-HK`/`pt-BR`/`ru`/`it`）。键按组件命名空间分组，如 `List.search_placeholder`（`list/list.rs:106`）、`Dock.Unnamed`（`dock/panel.rs:83`）。
- 运行时切语言：`pub fn locale() -> impl Deref<Target = str>`（`lib.rs:155`）、`pub fn set_locale(locale: &str)`（`:160`）。
- 应用自有文案：自己的 `locales/*.yml`，或在应用侧再调一次 `rust_i18n::i18n!` 合并 key 空间。
- 切 locale / 切主题后都要 `cx.refresh_windows()` 才会让已渲染文本更新（`crates/story/src/themes.rs:152`）。

墨记文案是中文：推荐启动时 `set_locale("zh-CN")`，让组件内建文案（列表搜索占位、Dock 未命名面板等）自动中文化，其余文案照旧传自己的字符串。

---

## 6. 图标

- 组件层 `IconName`（`crates/component/src/icon.rs:18`）是为兼容保留的**默认子集**；完整目录是 `gpui_kit_assets::IconName`（`icon.rs:11` 再导出 `IconNamed`）。
- 规模：`crates/assets/default-icons.txt` 共 **106** 个默认图标；`crates/assets/lucide.json` 记录 Lucide 全量 **1818** 个（版本 1.43.0）；仓库内 `*.svg` 共 1830 个。
- 用法：

```rust
Icon::new(IconName::Search).small()        // 元素
.child(IconName::Plus)                     // IconName 实现 RenderOnce，可直接当子元素
IconName::Folder.view(cx)                  // -> Entity<Icon>（icon.rs:42）
```

- 尺寸/颜色：`Sizable`（`.xsmall()/.small()/.large()`）+ `Styled`（`.text_color(...)`）；另有 `.rotate(radians)`:201、`.transform(...)`:189、`.path(SharedString)`:148、`.data(&[u8])`:167。
- 运行时换图标集：`set_icon_resolver(cx, |path, cx| Some(new_path))`（`icon.rs:92`）+ `resolve_icon_path`（:101）+ `cx.refresh_windows()`。
- 资产接入：`gpui_kit::assets::Assets` + `application().with_assets(Assets)`（`examples/sidebar/src/main.rs:192`）。

墨记现在用 `lucide-react`，而 gpui-kit 的图标就是 Lucide 1.43 全量，**名字基本一一对应**（`Plus`/`Search`/`Pin`/`Trash2`/`FileText`/`BookOpenText`/`Download`/`Upload`/`Eye`/`PencilLine`/`Columns2`/`Braces`/`RefreshCw`/`CircleAlert`/`Check`/`Cloud`/`Menu`/`X`/`TerminalSquare`）。这是迁移里最省事的一块；不在默认 106 子集里的走 `gpui_kit_assets::IconName`。

---

## 7. 缺口清单（component 层缺失、或需应用自行接线/自建的能力）

1. **base/component 层没有文件对话框组件**：workspace 无 `rfd` 依赖；但 GPUI 核心已原生提供，且 `gpui_kit` 直接再导出它（`pub use ::gpui::*`，`crates/kit/src/lib.rs:101`）。API：`cx.prompt_for_paths(PathPromptOptions { files, directories, multiple, prompt })`、`cx.prompt_for_new_path(&dir, Some("导出.md"))`（返回 oneshot，需在 `cx.spawn_in` 里 await）、以及 `cx.open_with_system`/`cx.reveal_path`。真实用法：`examples/markdown/src/main.rs:1380`（打开文件）、`examples/editor/src/main.rs:874`、`crates/story/src/stories/data_table_story.rs:1258`（导出 CSV）。Linux 走 XDG Desktop Portal，缺 portal 时该调用会报错（可用 `rfd` 兜底）；拿到路径后用 `std::fs` 读写。导入/导出因此只是异步接线工作，不难。
2. **Toast 组件**：组件层无 `toast` 模块；`crates/base/src/toast.rs` 只有 `ToastManager`/`ToastStack` 原语且未从 component 导出。**用 `Notification` 代替**（3.12）。
3. **`SearchInput` 组件**：不存在，用 `Input` + `prefix(Icon)` + `cleanable` 组合。
4. **Markdown 编辑器（编辑+实时预览一体）**：不存在。`TextView` 只读渲染；编辑用 `Textarea`（纯文本）或 `Editor`（代码，需 `language("markdown")` + tree-sitter feature）；分栏要自己用 `Resizable` 拼。
5. **`Modal` / `ConfirmDialog` / `Indicator` 独立类型**：前两者由 `Dialog` / `AlertDialog` 覆盖；`Indicator` 没有通用组件（只有 `speech::SpeechIndicator`），用 `Badge` 的 `.dot()` 代替。
6. **富文本所见即所得编辑器**：没有（无 contenteditable 式模型）。
7. **DataTable 的高级能力**（行分组折叠、单元格内联编辑、导出 CSV）：只到「列拖拽/排序/选择/固定列」，其余自建。
8. **树形表格 / Markdown 大纲联动**：`Tree` 是纯树视图，没有现成「大纲 → 跳转」（可用 `TextView::reveal_range` + `TreeState` 自己接）。
9. **Dock 之外的「多文档 Tab + 未保存态」现成方案**：`TabBar` 只画 UI；脏标记/关闭确认/会话恢复要自己管（Dock 的 `dump`/`load` 只做布局持久化，`dock_area.rs:817,895`）。
10. **全局快捷键注册表的 UI**：`Kbd` 只显示键帽，没有冲突检测/设置界面。
11. **HTTP 与后端调用**：gpui-kit 无关。墨记的 Express + `better-sqlite3` 需另择方案（本地 SQLite 用 `rusqlite`，或保留 HTTP client 调本地服务）。
12. **本地持久化**：无内建 KV/DB（仅 Dock 布局有 serde 结构）。
13. **系统托盘（tray）**：有 `native_menu` 菜单，无托盘 API。
14. **List 的搜索命中高亮**：List 内建搜索只过滤不高亮；`TextView` 有 `set_range_highlights`（`state.rs:686`）可在预览侧做。

---

## 8. 墨记功能 → 组件映射表

| 墨记功能 | React 现状 | 推荐 gpui-kit 组合 | 关键 API | 缺口/风险 |
| --- | --- | --- | --- | --- |
| 应用骨架（侧栏+主区） | `App.tsx` flex | `h_flex()` + `Sidebar` + `v_flex()` | sidebar/mod.rs:250 | 低 |
| 品牌头（Logo+墨记+关闭） | `Sidebar.tsx` `.brand` | `SidebarHeader` + `Icon`/`Button` | sidebar/header.rs:22 | 低 |
| 新建笔记 + `⌘N` 提示 | `.new-note-button` | `Button::primary().icon(Plus)` + `Kbd` | button.rs:250/408；kbd.rs:33 | 低 |
| 搜索笔记 | `<input type=search>` | `Input` + `Icon::Search` + `cleanable(true)` | input.rs:235/298/339 | 无 `SearchInput` |
| 笔记列表（标题/摘要/时间/置顶） | `<ul>` + map | `List` + `ListDelegate` + 自定义 `ListItem` | list.rs:104/751；delegate.rs:10 | **item 必须等高**；置顶用 `sections_count` |
| 空列表 | 文案 | `Empty` + `EmptyHeader` + `EmptyMedia(Icon)` | empty.rs:23/98/108 | 低 |
| 列表加载骨架 | 自绘 | List 内置 Skeleton loading 或 `Skeleton` | delegate.rs:100；skeleton.rs:17 | 低 |
| 编辑器（Markdown 源码） | `<textarea>` | `Textarea` + `TextareaState` | textarea.rs:70；base state.rs:13141 | 无 Markdown 语法高亮编辑 |
| 编辑/分栏/预览切换 | `ViewMode` + CSS | `TabBar.segmented()` 或 `ButtonGroup` | tab_bar.rs:107/173/187 | 低 |
| Markdown 预览（GFM 表格/代码块） | `marked` + DOMPurify | `TextView::new(&TextViewState::markdown(...))` | text_view.rs:286/316；state.rs:182 | 低；GFM 默认开 |
| 代码块高亮/复制 | 前端 highlight | `TextView.code_block_highlighter/actions` + `Clipboard` | text_view.rs:477/492；clipboard.rs:37 | 需 tree-sitter/syntect feature |
| 分栏拖拽宽度 | CSS resize | `h_resizable` + `resizable_panel().size_range(...)` | resizable.rs:29；base panel.rs:290 | 低 |
| 工具栏（模式/置顶/导入/导出/刷新/API） | `Toolbar.tsx` | `Toolbar`/`ButtonGroup` + `Button` + `DropdownButton` | toolbar.rs；button_group.rs:45；dropdown_button.rs:46 | 低 |
| 保存状态（saved/unsaved/saving/error） | 4 态文案 | `Spinner` + `Tag`/`Badge`/`Alert` | spinner.rs:20；tag.rs:134；alert.rs:91-112 | 低 |
| 置顶笔记 | Pin 按钮 | `Button.toggled(bool)` 或 `Toggle` | button.rs:526；toggle.rs:73 | 低 |
| 删除确认 | `ConfirmDialog.tsx` | `AlertDialog.confirm()` / `open_alert_dialog` | alert_dialog.rs:97；window_ext.rs:101 | 低（强项） |
| API Token 对话框 | `ApiDialog.tsx` | `Dialog` + `Form`/`Field` + `Input.masked(true)` | dialog.rs:366/396/440；state.rs:12937 | 低 |
| 保存成功/失败 toast | 自绘 toast | `Notification::success/error` + `push_notification` | notification.rs:210/224；window_ext.rs:118 | **无 Toast 名称** |
| 内联错误提示 | error banner | `Alert::error(id, msg).banner()` | alert.rs:112/140 | 低 |
| 快捷键（⌘N/⌘S/⌘B…） | `keydown` | `actions!` + `cx.bind_keys` + `on_action` | list/list.rs:36-49；popover_story.rs:30-46 | 无管理 UI |
| 快捷键提示 | `<kbd>` | `Kbd::new(Keystroke)` / `Kbd::format` | kbd.rs:33/107 | 低 |
| 深/浅色切换 | class + CSS 变量 | `Theme::change(ThemeMode::Dark, None, cx)` + `refresh_windows` | theme/mod.rs:408 | 低（20+ 主题） |
| 跟随系统深浅 | `prefers-color-scheme` | `Theme::sync_system_appearance` / `From<WindowAppearance>` | theme/mod.rs:374/864 | 低 |
| 图标 | `lucide-react` | `Icon::new(IconName::X)` | icon.rs:115/136；assets | 基本 1:1 |
| 文件导入 | `<input type=file>` | GPUI 原生 `cx.prompt_for_paths` + `cx.spawn_in` + `std::fs` | markdown/src/main.rs:1380；editor/src/main.rs:874 | 异步接线；Linux 缺 portal 会失败 |
| 文件导出/下载 | Blob 下载 | GPUI 原生 `cx.prompt_for_new_path` + `std::fs` | data_table_story.rs:1258 | 同上；`rfd` 可兜底 |
| 笔记持久化 | 后端 SQLite | 无 | — | 自选 `rusqlite` + 自建 schema |
| 后端 REST API | Express | 无 | — | 自选 HTTP client 或直接嵌 SQLite |
| 窗口标题/最小尺寸 | 浏览器 tab | `WindowOptions` + `TitleBar::window_options()` | title_bar.rs:84 | 低 |
| 通知计数 | 自绘 | `Badge::new().count(n).max(99)` | badge.rs:65/77 | 低 |
| 多面板/多文档（若要做） | 无 | `Dock` + `DockLayout::tabs()` + `Panel` | dock/mod.rs:196；dock_area.rs:126 | 偏重，非首选 |
| 命令面板 ⌘K（若要做） | 无 | `command` 模块 + `PopupMenu` | lib.rs:44；command_story.rs | 中（需自定义 entry） |

---

## 附录 A：仓库内可运行参考

| 参考 | 路径 | 看什么 |
| --- | --- | --- |
| Hello World | `examples/hello_world/src/main.rs` | 最小启动、Button |
| Sidebar | `examples/sidebar/src/main.rs` | 侧栏三态折叠、菜单树 |
| Markdown | `examples/markdown/src/main.rs` | TextView 插件、代码块操作、`MarkdownExtensions` |
| Stream Markdown | `examples/stream-markdown/src/main.rs` | `push_str` 流式 + `stream_fade` |
| Max Lines | `examples/text_max_lines/src/main.rs` | `max_lines` + `is_clamped` + 展开按钮 |
| Dock | `examples/dock/src/main.rs` | DockArea 布局、Panel、布局持久化 |
| Editor | `examples/editor/src/main.rs` | EditorState 代码编辑 |
| Story 总览 | `crates/story/src/stories/*.rs` | 各组件真实用法；`list_story`/`data_table_story`/`dialog_story`/`notification_story`/`sidebar_story`/`tabs_story`/`settings_story` 价值最高 |
| 动效规范 | `docs/STYLING-AND-MOTION.md` | 状态优先级、圆角规则、motion 原语（官网 `website/component/*.md` 作旁证） |

## 附录 B：易踩坑清单

- `Input`/`Textarea`/`Editor`/`Select`/`Combobox`/`List`/`Table` 都是 **State + Element 分离**：状态 `cx.new(|cx| XxxState::new(window, cx))`，元素每帧重建。
- 输入框变更**没有**元素级 `on_change`，订阅 `InputEvent::Change`（`base/src/input/base/state.rs:139`）；`List` 内建搜索默认**关闭**（`searchable: false`，`list/list.rs:120`），外接受控搜索用 `set_query`（:227）。
- `List` item 必须等高（`delegate.rs:41`）；两行摘要请用固定行高 + `overflow_hidden`。
- 弹层（Dialog/Popover/Menu/Notification）依赖窗口里的 `Root`；自己 `cx.open_window` 不包 `Root` 会静默不显示。
- 圆角一律从 `theme.radius*` 取，别写 `rounded_md()` 字面量（`docs/STYLING-AND-MOTION.md:156-187`）；`Theme::global_mut` 改字段后滚动条不刷新，走 `Theme::update`；同一列表里每个 `Button`/`Popover` 的 `ElementId` 必须唯一，否则状态串台。

*本文所有 `文件:行号` 基于 `/home/andy/work/github/gpui-kit` 当前工作树；若上游更新导致行号漂移，以符号名检索为准。*