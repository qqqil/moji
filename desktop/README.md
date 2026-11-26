# 墨记 · 桌面版（GPUI Kit）

「墨记」桌面笔记应用的 Rust / GPUI 原生骨架，与仓库根目录的 React + Express 网页版共享同一套产品概念（搜索、置顶、Markdown 实时预览、自动保存、删除确认、深色模式）。

当前版本是 **可编译、可运行的原生 MVP**：普通笔记保存在进程内存中（`InMemoryRepo`），通过文件管理器或命令行打开的 Markdown 文件会写回原文件。UI 全部使用 [GPUI Kit](https://gpui-kit.com) 原生组件，不依赖浏览器、不发起外部网络请求；单实例接管仅使用本机回环地址。

- 入口：`src/main.rs`（窗口、快捷键 action）
- 主视图：`src/app.rs`（侧栏 / 工具栏 / 编辑器 / 预览 / 状态栏）
- 数据层：`src/model.rs`（`Note`、`NotesRepo`、`InMemoryRepo`、REST 后端注释示例）

## 构建与运行

**最简单：用仓库自带脚本**（自动设置 `CARGO_HOME` / `CARGO_TARGET_DIR`，不用手敲长路径）：

```bash
cd desktop
./build.sh            # 一键编译（debug），完成后打印可执行文件路径
./build.sh --release  # 一键编译 release
./build.sh --run      # 编译后直接运行（需要真实桌面会话）
./check.sh            # 仅编译检查（headless 验收，无需显示器）
./run.sh              # 仅运行（需要真实桌面会话 X11/Wayland）
./install.sh          # release 编译、用户级安装并设为 Markdown 默认程序
./run.sh --release -- README.md  # 打开并编辑指定 Markdown 文件
```

`build.sh` 会自动处理「离线失败 → 联网解析一次」的回退，并在结束时打印产物路径与大小。
脚本会把 `CARGO_HOME` 指到 `notes/.cache/cargo-home`、`CARGO_TARGET_DIR` 指到 `notes/.cache/gpui-target`；
若共享缓存存在则自动 `--offline`，否则联网解析一次。你自己的 `~/.cargo` 可写、不想用共享缓存时，
先 `export CARGO_HOME=...` 再运行脚本即可（脚本尊重已有环境变量）。

**手动等价命令**（注意是完整绝对路径，不是 `...` 占位符）：

```bash
export CARGO_HOME=/home/andy/work/github/notes/.cache/cargo-home
export CARGO_TARGET_DIR=/home/andy/work/github/notes/.cache/gpui-target
export CARGO_INCREMENTAL=0

cd /home/andy/work/github/notes/desktop
nice -n 5 cargo check --locked --offline -j 8   # 编译检查
nice -n 5 cargo build --locked --offline -j 8   # 可选：链接出可执行文件
nice -n 5 cargo run   --locked --offline        # 需要 Linux 桌面会话
```

> ⚠️ **常见错误**：把文档里的 `.../.cache/cargo-home` 原样粘进终端。`...` 是占位符，会被当成相对路径
> `desktop/.../.cache/cargo-home`（一个空的全新 CARGO_HOME），离线索引里没有依赖，于是报
> `no matching package named gpui-pre-macros found`。请用上面的脚本或完整绝对路径。
>
> `gpui-kit` 通过路径依赖引入：`gpui-kit = { path = "/home/andy/work/github/gpui-kit/crates/kit" }`。
> gpui-kit 仓库是只读的，本项目没有修改它；`Cargo.toml` 里的空 `[workspace]` 让本 crate 成为独立 workspace。
> 首次解析依赖如果 `--offline` 失败，去掉 `--offline` 跑一次即可（USTC 镜像可用），之后 `--locked` 生效。

## 功能演示

启动后窗口默认 1180×780，左右分栏：

| 功能 | 操作 |
| --- | --- |
| 笔记列表 | 左侧展示 3 条预置中文笔记，置顶分组在前，条目显示标题 + 相对更新时间 |
| 搜索 | 左上搜索框输入关键字，按标题 / 正文实时过滤（`Ctrl/Cmd + F` 聚焦） |
| 选中高亮 | 点击列表项切换笔记，当前项高亮（Sidebar active 态） |
| 新建 | 左下「新建笔记」按钮或 `Ctrl/Cmd + N`，自动聚焦标题输入框 |
| 阅读模式 | 默认模式；标题为纯文本，正文直接渲染 Markdown，不显示编辑器 |
| 预览模式 | 左侧标题 / 正文编辑，右侧实时预览；`Ctrl/Cmd + E` 或工具栏眼睛按钮切换，新建笔记自动进入该模式 |
| 目录树 | 「文件 → 打开目录…」或 `Ctrl/Cmd + O` 打开系统目录选择对话框，后台扫描目录和文件；按目录用途及文件格式显示不同图标，Markdown 文件可点击编辑，其他文件仅展示；支持子目录展开、文件名过滤、当前文件高亮；目录根节点和当前文件提供关闭图标，工具栏也可关闭当前文件，均不删除原文件 |
| 会话恢复 | 启动时恢复上次打开的外部 Markdown 文件和目录；侧栏「最近打开」按 LRU 顺序展示最多 10 个文件 / 目录，点击可重新打开；条目右侧的关闭图标会关闭当前项并将其从最近列表剔除 |
| 重复打开 | 从文件管理器、命令行或最近列表重复打开文件时，不新建窗口；已有窗口会被激活并重新读取文件。已保存文件直接加载磁盘最新内容，待保存修改会先写入再刷新 |
| 剪贴板 | 编辑器支持文字 `Ctrl/Cmd+C/V`；剪贴板图片或图片文件可粘贴为 Markdown，并保存到文档旁 `assets`；选中完整图片 Markdown 后 `Ctrl/Cmd+C` 复制图片本身；支持本地相对图片预览 |
| Mermaid | 代码块在后台通过本机 Chrome/Chromium 渲染为 PNG 并缓存，支持中文、流程图和时序图等；可通过 `MOJI_CHROME` 指定浏览器路径 |
| LaTeX 公式 | 行内 `$…$` 与独立 `$$…$$` 公式；MathJax 在后台生成原生 SVG，支持字号、主题色和行内基线 |
| 置顶 | 工具栏星标按钮，置顶后进入「置顶」分组 |
| 删除确认 | 工具栏删除按钮 → 原生 `AlertDialog` 确认，确认后删除并选中下一篇 |
| 自动保存 | 编辑后状态先变「● 保存中…」，防抖 700ms 后写入仓库；外部 Markdown 文件由后台队列顺序写回原路径。`Ctrl/Cmd + S` 立即保存 |
| 缩放优化 | 连续调整窗口大小时暂停编辑区与 Markdown 重排，停止 160ms 后恢复并还原焦点；预览复用持久 `TextViewState`，解析在后台执行 |
| 深色模式 | 左上角月亮 / 太阳按钮，切换 GPUI Kit 主题 `Theme::change(ThemeMode::Dark/Light)` |
| 状态栏 | 底部显示笔记总数 / 置顶数、当前视图模式、全部快捷键提示 |

快捷键（`actions!` + `KeyBinding`，同时绑定 `ctrl-*` 与 `cmd-*`）：

| 快捷键 | Action | 功能 |
| --- | --- | --- |
| `Ctrl/Cmd + O` | `OpenDirectory` | 打开系统目录选择对话框 |
| `Ctrl/Cmd + N` | `NewNote` | 新建笔记 |
| `Ctrl/Cmd + F` | `FocusSearch` | 聚焦搜索框 |
| `Ctrl/Cmd + S` | `SaveNow` | 立即保存 |
| `Ctrl/Cmd + E` | `TogglePreview` | 切换阅读 / 预览模式 |

## Web 功能 → 桌面端代码映射

| 网页版（React + Express） | 桌面版（Rust + GPUI Kit） |
| --- | --- |
| `src/App.tsx` 整体布局 | `src/app.rs::NotesApp::render`：`h_flex` = `Sidebar` + 主区 `v_flex` |
| `src/components/Sidebar.tsx` 搜索 / 列表 / 分组 | `render_sidebar` + `Sidebar` / `SidebarGroup` / `SidebarMenuItem` / `InputState` |
| `src/components/Editor.tsx` | `Textarea` / `TextareaState`（gpui-component） |
| `src/components/Preview.tsx`（react-markdown） | `TextView::markdown(...).selectable(true).scrollable(true)` |
| `src/components/Toolbar.tsx` 工具栏 / 保存状态 | `render_toolbar` + `Button` + `SaveStatus` |
| `src/components/ConfirmDialog.tsx` 删除确认 | `window.open_alert_dialog(cx, ...)` + `AlertDialog` |
| `src/hooks/useNotes.ts` 自动保存防抖 | `mark_dirty`：`cx.spawn` + `cx.background_executor().timer(700ms)` + `persist` |
| `src/hooks/useNotes.ts` 置顶排序 | `visible.sort_by(pinned desc, updated_at desc)` |
| `src/lib/api.ts` REST 调用 | `model.rs::NotesRepo` trait；`InMemoryRepo` 现用，REST 实现已写好注释模板 |
| 深色模式切换 | `Theme::change` + `ThemeMode` |
| `shared/types.ts::Note` | `model.rs::Note { id, title, content, pinned, updated_at }` |

## 用到的 GPUI Kit API

- 应用入口：`gpui_kit::application()`、`gpui_kit::init(cx)`、`gpui_kit::open_window(...)`、`WindowOptions` / `WindowBounds`
- 布局与样式：`div` / `h_flex` / `v_flex`、`Styled`、`FluentBuilder::when`、`ActiveTheme::theme()` 主题色
- 组件：`Button`（primary / ghost / danger / selected / disabled / tooltip / icon）、`Input`、`Textarea`、`Sidebar` 系列、`TextView`（Markdown）、`StatusBar`、`AlertDialog`（经 `WindowExt::open_alert_dialog`）、`Icon` / `IconName`
- 状态与事件：`Entity<InputState>` / `Entity<TextareaState>`、`cx.subscribe_in` + `InputEvent::Change`、`cx.listener`、`cx.spawn`、`FocusHandle` / `track_focus`
- 快捷键：`gpui_kit::actions!` + `KeyBinding` + 根元素 `.on_action(...)`
- 主题：`Theme::change(ThemeMode::{Light,Dark}, None, cx)`

## 数据层与接入真实后端

`src/model.rs` 定义：

```rust
pub trait NotesRepo {
    fn list(&self) -> Vec<Note>;
    fn create(&mut self, title: String, content: String) -> Note;
    fn update(&mut self, note: Note);
    fn delete(&mut self, id: u64) -> bool;
}
```

- 当前实现 `InMemoryRepo::seeded()`：3 条中文示例笔记，退出进程即丢失。
- 文件末尾附有 `RestRepo` 注释模板与**真实 Web 契约**（`src/lib/api.ts`、`server/routes/notes.ts`、`shared/types.ts`）：
  - `GET    /api/notes`        → `{ notes: Note[], total }`
  - `POST   /api/notes`        → `201 { note }`
  - `GET    /api/notes/:id`    → `{ note }`
  - `PATCH  /api/notes/:id`    → `{ note }`（只传改动字段）
  - `DELETE /api/notes/:id`    → `204`
  - `Note`: `id` 为 UUID 字符串，`updatedAt` 为 ISO-8601 UTC 字符串；鉴权 `Authorization: Bearer $NOTES_API_TOKEN`
- **骨架与真实契约的差异**（接后端时要一起改）：`Note.id` 现在是 `u64`（真实为 `String`）、
  `updated_at` 是秒级 `u64`（真实为 ISO-8601 `String`）、更新用 `PATCH` 而非 `PUT`、
  列表/单条响应有 `notes`/`note` 信封（不是裸数组）。
- 启用方式：在 `Cargo.toml` 添加 `reqwest` / `serde` → 按真实契约把 `model.rs` 的 `Note`
  与 `NotesRepo` 改成 `id: String` 版本 → 在 `NotesApp::new` 里把
  `Box::new(InMemoryRepo::seeded())` 换成 `Box::new(RestRepo::new(base_url, token))`。
  UI 层无需改动（`NotesRepo` 已隔离实现）。

## 已知限制 / 下一步

1. **普通笔记不持久化**：内置笔记和新建笔记保存在内存仓库，重启丢失；下一步接 REST（模板已给）或 `rusqlite` 本地 SQLite。直接打开的外部 Markdown 文件会持久化保存。
2. **外部文件保存**：仅支持 UTF-8 文本；写入失败时状态栏显示「保存失败」。
3. **GUI 运行**：已在 X11 会话（`DISPLAY=:0`）真实启动，窗口标题「墨记 — 桌面笔记」、进程稳定存活；但本 VM 无 `/dev/dri`、Vulkan 无设备，帧捕获为黑屏，**渲染效果需在有显卡的桌面会话验证**。
4. **REST 错误处理未接 UI**：真实接入后建议增加失败态（对应网页版 `saveState: 'error'`）与重试。
5. **未实现网页版的导入 / 导出 / Agent API 弹窗**：桌面端只保留核心笔记闭环，后续可按同样组件模式补充。
6. **单窗口单实例**：没有多窗口、托盘、全局快捷键；可在后续迭代补充。
7. **Markdown 组件能力**：`TextView` 支持基础 Markdown、代码块、表格、LaTeX 公式和 Mermaid；其他高级插件未启用。
8. **Mermaid 图像为静态 PNG**：支持离线显示与缓存，但图内链接、缩放和拖动交互不可用；渲染依赖本机 Chrome/Chromium。
9. **LaTeX 使用 MathJax**：覆盖常见 LaTeX 语法，不提供完整 TeX Live 宏包和自定义 TeX 引擎能力。
10. **目录树范围**：仅显示非隐藏目录中的 Markdown 文件，最多 5000 项；目录通过系统选择对话框打开。

## 验证记录

见 [`BUILD-LOG.md`](./BUILD-LOG.md)：`cargo check` 与 `cargo build` 的命令、耗时与结果。