# 墨记 Web → GPUI Kit 原生桌面端：移植映射与实施计划

> 基线：`notes/` 当前 HEAD（React 19 + Vite + Express 5 + better-sqlite3）；目标框架 `gpui-kit 0.9.1` / `gpui-pre 0.3.12`（只读检出 `/home/andy/work/github/gpui-kit`，`Cargo.toml:52-69`）。
> 所有 gpui-kit 结论均带 `文件:行号`；未在源码中证实的 API 不出现，能力缺口显式标注。本文不修改 `desktop/`，只对其骨架（`desktop/src/main.rs`、`model.rs`）做命名对齐与纠偏。

## 0. 一页结论

| 决策点 | 结论 | 理由 |
| --- | --- | --- |
| 数据层 | **方案 B（内嵌 SQLite）为长期唯一事实源**；过渡期用方案 A（REST）藏在同一 `NotesRepo` 后 | 单用户桌面应用，SQLite 就是现有真身（`server/db.ts:23-34`）；去掉 Node 运行时，启动/离线/打包全面简化 |
| Agent API | **保留**：可选内嵌本地 HTTP 服务，复用现有契约、Bearer Token、`/api/openapi.json` | Agent 是产品卖点；本地服务天然只暴露 `127.0.0.1` |
| 正文编辑器 | **`Textarea`（`TextareaState`）**，不用代码编辑器 `Editor` | 笔记 = 长文 + 软换行 + 中文 IME；`Editor` 面向源码（行号/折叠/语法高亮），语义不合 |
| 标题 | 单行 `Input`（`InputState`） | 对齐 `<input maxLength={200}>`；`Input` 无 `maxLength`，需在 change 时截断 |
| Markdown 预览 | **`TextView::markdown`** + `syntect` feature | GFM 由 `ParseOptions::gfm()` 提供（`crates/base/src/text/markdown_ext.rs:457-458`）；无浏览器/JS 执行，安全模型强于 DOMPurify |
| 主题 | 自定义 `Theme`（墨绿纸感）+ 亮/暗双模 | Web 只有亮色；`ThemeMode` 是桌面原生能力（`crates/component/src/theme/mod.rs:835`），属新增 |
| 主要缺口 | 钥匙串、SQLite、HTTP 封装、自动更新、单实例 | gpui-kit 的 base/component 不提供，需应用自带 crate 或自研（§3.8、§9）；**文件对话框不算缺口**，GPUI 核心已提供（§3.5） |

结论：**这是「界面重写 + 数据层下沉」而非翻译**。约 60% UI 可用现成组件（`List`/`Button`/`Dialog`/`StatusBar`/`TextView`/`Textarea`），40% 是窗口 chrome、自动保存状态机、主题与文件 I/O 的重新设计。

## 1. 现状盘点

### 1.1 运行形态与代码地图

| 部分 | 文件 | 说明 |
| --- | --- | --- |
| 入口/根视图 | `src/main.tsx:1-10`、`index.html:1-15`、`src/App.tsx:21-232` | React `StrictMode` + `#root`、`lang="zh-CN"`；根视图组合侧栏/工具栏/编辑/预览/弹窗并持有 viewMode/抽屉/删除目标 |
| 状态机 | `src/hooks/useNotes.ts:14-285` | 唯一数据源：列表、当前笔记、查询、保存态、鉴权 |
| 列表 | `src/components/Sidebar.tsx:39-140` | 品牌、新建、搜索、列表、Agent API 入口 |
| 工具栏 | `src/components/Toolbar.tsx:43-105` | 面包屑、编辑/分屏/预览、保存态、置顶/刷新/导入/导出 |
| 编辑器 | `src/components/Editor.tsx:46-151` | 标题、10 个格式化按钮、`<textarea>`、快捷键 |
| 预览 | `src/components/Preview.tsx:9-34` | `marked` + `DOMPurify` 渲染 HTML |
| 弹窗 | `ApiDialog.tsx:19-145`、`ConfirmDialog.tsx:11-41` | Token/curl/端点清单；删除确认 |
| 客户端/Markdown | `src/lib/api.ts:33-88`、`shared/types.ts:1-30`、`src/lib/markdown.ts:1-35` | `fetch` 封装、Bearer Token、错误映射；GFM + `breaks`、白名单清洗、纯文本摘要 |
| 服务端 | `server/index.ts:11-78`、`routes/notes.ts:12-102`、`db.ts:17-147`、`auth.ts:4-31` | Express 5、JSON 2MB、SQLite、常量时间 Token 比较 |
| 样式 | `src/styles.css:3-1950` | 1950 行手写 CSS；CSS 变量调色板；4 档媒体查询 |

### 1.2 UI 区域（尺寸/配色/行为）

| 区域 | 精确值 |
| --- | --- |
| 侧栏 | 宽 286px（`styles.css:108`），≤1260px 时 258px（`:1640-1644`）；背景 `#f2f4ee`，右边框 `#dde2d9` |
| 品牌 | 高 76px；徽标 39px/圆角 11px/`--accent #285b4b`；中文衬线标题（`:117-156`） |
| 新建按钮 | 高 43px、圆角 9px、白字、右侧 `⌘ N` kbd（`:167-203`） |
| 搜索框 | 高 38px、无边框、聚焦白底（`:205-251`）；输入后 220ms 才请求（`useNotes.ts:148-157`） |
| 笔记项 | 选中：白卡 + 左侧 3px 墨绿竖条（`:293-308`）；标题 13px/600、摘要 2 行截断 11px、时间 9px |
| 删除按钮 | 默认 `opacity:0`，hover 显现（`:368-392`） |
| 工具栏 | 高 64px，三列网格 `1fr auto 1fr`（`:527-538`）；分段控件「编辑/分屏/预览」（`Toolbar.tsx:68-78`）；保存态四文案（`:36-41`） |
| 内容区 | `grid` 两列；`mode-edit`/`mode-preview` 单列并隐藏另一栏（`:684-725`） |
| 两栏底色 | 编辑 `#fffefa`、预览 `#f7f8f3`，中缝 1px（`:693-708`） |
| 标题行 | Noto Serif SC，`clamp(23px,2.15vw,31px)`，字重 700（`:782-803`） |
| 正文 | 等宽 13px、行高 1.95、`tab-size:2`、无 resize（`:850-869`） |
| 预览正文 | 最大宽 780px、13px/1.9、标题衬线（`:897-1078`） |
| 状态栏 | 高 26px、8px 字：本地服务端 / Markdown·UTF-8 / 字数（`App.tsx:196-200`） |
| 空状态 | 大标题「让下一个想法，从这里开始。」+ 新建/导入（`App.tsx:181-192`） |
| 错误条 | 浅红 `#fbefea`，可关闭（`:1251-1275`）；弹窗遮罩 42% 黑 + 5px 模糊、圆角 15px（`:1277-1306`） |

主题只有亮色：无 `prefers-color-scheme`，`index.html:6` 固定 `theme-color #f4f5f0`。字体走 Google Fonts（`styles.css:1`）：`DM Sans` + `Noto Sans SC` + `Noto Serif SC`。

### 1.3 交互清单（必须 1:1 保留）

| 交互 | 触发 | 行为 |
| --- | --- | --- |
| 新建 | 按钮 / `Ctrl(⌘)+N` | flush 当前稿 → `POST`，标题「未命名笔记」，插列表顶部，窄屏切编辑（`App.tsx:52-58,66-70`） |
| 选择 | 点击列表项 | 先 flush → `GET /:id`；请求序号防竞态；窄屏关抽屉（`useNotes.ts:159-176`，`App.tsx:75-78`） |
| 编辑 | 标题/正文输入 | 本地立即更新，700ms 防抖后 `PATCH`（`useNotes.ts:178-192`） |
| 立即保存 | `Ctrl(⌘)+S` | 清定时器，循环持久化到 `savedRevision === dirtyRevision`（`:114-124`） |
| 删除 | 列表删除按钮 | 先确认弹窗；确认后 `DELETE`；删当前则选剩余第一篇（`App.tsx:107-113`，`useNotes.ts:209-225`） |
| 搜索 | 搜索框 | 220ms 防抖 → `GET ?query=`；标题+正文 `LIKE`（`server/db.ts:92-100`） |
| 置顶 | 工具栏 Pin | 本地翻转并防抖保存；排序：置顶优先、`updatedAt` 倒序（`useNotes.ts:7-12`） |
| 视图切换 | 分段控件 | `edit`/`split`/`preview`；初始 `<800px` 为 `edit`（`App.tsx:41`） |
| 导入/导出 | 工具栏/空状态 | 导入 ≤1.5MB、首个 `# 标题` 作标题并剥离（`App.tsx:80-94`）；导出为 `.md`、文件名清洗（`:96-105`） |
| 刷新 | 工具栏/窗口 focus | 先 flush，并行拉列表与当前笔记；404 回退首篇（`useNotes.ts:227-264`） |
| Token | Agent API 弹窗 | 存 `localStorage`；提交用 `list('')` 验证，失败留在弹窗（`api.ts:10-31`，`App.tsx:115-125`） |
| 401 | 任意请求 | 置 `needsAuth` 并自动开弹窗（`useNotes.ts:38-44`，`App.tsx:48-50`） |

### 1.4 `useNotes` 状态机与自动保存（移植核心）

Web 用「修订号 + 单飞 Promise + 重试定时器」实现可靠自动保存，最容易在 Rust 重写时丢掉：

- 状态：`dirtyRevisionRef` / `savedRevisionRef`；保存态 `saved|unsaved|saving|error`（`useNotes.ts:5,27-28`）。
- 输入：`dirty += 1`、更新本地与列表、置 `unsaved`、清旧定时器、重置 700ms（`:178-192`）。
- 持久化：单飞（有 `savePromiseRef` 则复用）；快照三字段发 `PATCH`；成功后若仍是当前笔记且无更新修订 → 用服务端返回覆盖并置 `saved`；否则置 `unsaved`，300ms 后重试（`:58-112`）。
- 强制保存：`while (saved !== dirty) await persist()`，失败即中止后续操作（`:114-124`）。
- 切换/新建前置：`flush` 失败则不切换、不新建（`:162,195`）。
- 列表加载：有未保存内容时，列表响应中同 id 项替换为本地版本，避免闪回（`:126-146`）。
- 删除当前：清保存定时器、选剩余第一篇、重置修订（`:214-218`）。

```ts
// useNotes.ts:178-192 的精髓
dirtyRevision += 1;
setSaveState('unsaved');
clearTimeout(saveTimer);
saveTimer = setTimeout(() => persist(), 700);
// persist 成功：仅当 savedRevision === revision 且仍是当前笔记才回写服务端版本
```

### 1.5 搜索与置顶排序（必须复刻，不能「类似」）

1. 搜索是服务端 `LIKE '%q%'`，同时匹配 `title` 与 `content`；查询 >200 字符返回 400（`server/routes/notes.ts:51-59`）。
2. 排序有两份实现：SQL `ORDER BY pinned DESC, updated_at DESC`（`server/db.ts:96-97`）与前端 `sortNotes`（`useNotes.ts:7-12`）。桌面端**只保留一份**。
3. `updatedAt` 是 ISO-8601 UTC 字符串（`toISOString()`，`server/db.ts:107,137`），字符串比较 = 时间比较。
4. 置顶同样走防抖保存；置顶后立即重排（`updateListNote`→`sortNotes`，`useNotes.ts:52-56`）。
5. 列表摘要由 `plainTextExcerpt` 生成：去代码块/图片/链接/列表标记，压空白，截 88 字符（`src/lib/markdown.ts:24-35`）。

### 1.6 Markdown 管线（Web）

- `marked.setOptions({ gfm: true, breaks: true })`：GFM 表格/任务列表/自动链接；**单换行变 `<br>`**（`src/lib/markdown.ts:4-7`）。
- `DOMPurify.sanitize(html, { USE_PROFILES:{html:true}, FORBID_TAGS:['style','form'] })`；`<a>` 统一加 `target=_blank rel="noopener noreferrer nofollow"`（`:9-22`）。
- 预览：正文 `trim()` 为空显示占位，否则先渲染标题 `<h1>` 再渲染 HTML；`useMemo` 每次按键重算，无节流（`Preview.tsx:10-28`）。

### 1.7 REST API、鉴权与错误

| 方法 | 路径 | 行为 | 码 |
| --- | --- | --- | --- |
| GET | `/api/notes?query=` | `{notes,total}`，置顶优先/更新时间倒序 | 200/400 |
| POST | `/api/notes` | 体可为空；`{note}` | 201/400 |
| GET | `/api/notes/:id` | `{note}` | 200/404 |
| PATCH | `/api/notes/:id` | 至少一个字段；`COALESCE` 局部更新；`{note}` | 200/400/404 |
| DELETE | `/api/notes/:id` | 无响应体 | 204/404 |
| GET | `/api/health`、`/api/openapi.json` | 无鉴权 | 200 |

- 鉴权：仅当 `NOTES_API_TOKEN` 非空启用；`Authorization: Bearer <token>`，`timingSafeEqual` 比较（`server/auth.ts:4-31`），失败带 `WWW-Authenticate`。
- 约束：标题 ≤200 字符、正文 ≤1,000,000 字符、JSON ≤2MB（`routes/notes.ts:31-39`、`index.ts:16`），超限 413（`:42-48`）。
- 错误体统一 `{ error:{ code, message } }`（`shared/types.ts:25-30`）；网络失败单独映射「无法连接笔记服务」（`api.ts:44-46`）。
- 服务端同时托管前端静态文件（`server/index.ts:31-40`），监听 `0.0.0.0:3001`（`:12-13`）。

### 1.8 导入导出（桌面端需重写）

- 导入：隐藏 `<input type=file>`（`App.tsx:203-213`）；读文本 → 首个 `# ` 标题提取 → `POST`；≤1.5MB（`:80-84`）。
- 导出：拼 `# title\n\ncontent` → `Blob` → `<a download>`；文件名清洗（`:96-105`）。桌面端无 `<input type=file>`/`Blob`，改用 GPUI 核心的文件对话框 `cx.prompt_for_paths`/`prompt_for_new_path`（经 `gpui_kit::*` 再导出，`crates/kit/src/lib.rs:101`）+ `std::fs`，属「接线 + 异步」，**不是缺口**。

### 1.9 持久化与数据模型（迁移硬约束）

```sql
-- server/db.ts:23-34
CREATE TABLE IF NOT EXISTS notes (
  id TEXT PRIMARY KEY, title TEXT NOT NULL, content TEXT NOT NULL DEFAULT '',
  pinned INTEGER NOT NULL DEFAULT 0, created_at TEXT NOT NULL, updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_notes_order ON notes (pinned DESC, updated_at DESC);
```

- `journal_mode=WAL`、`foreign_keys=ON`（`:21-22`）；库默认 `./data/notes.db`（`:17`）。
- `id` 是 `randomUUID()` 字符串（`:109`）——**`desktop/src/model.rs:13` 当前是 `u64`，必须改 `String`**。
- 空标题落库为「未命名笔记」（`:115,127`）；首启种子固定置顶（`:81-90`）。

### 1.10 响应式断点（桌面只保留语义）

| 断点 | 变化 | 桌面处理 |
| --- | --- | --- |
| ≤1260px / ≤1050px | 侧栏 258px；隐藏保存文案/面包屑；Agent 按钮只剩图标 | 侧栏可拖拽 240–360px（默认 280）；工具栏 flex 自适应 |
| ≤800px / ≤600px | 抽屉侧栏、强制单栏、隐藏分屏 | 不做；窗口最小 880×600 |
| `prefers-reduced-motion` | 关闭动画 | 用系统减少动效设置（`crates/base/src/reduce_motion.rs`） |

### 1.11 Web 独有、桌面应删除

移动抽屉/汉堡/遮罩、`100dvh`、`window.innerWidth` 分支、`localStorage` Token、`window.location.origin`、`Blob` 下载、`File.text()`、DOMPurify、静态资源服务与 `NODE_ENV` 分支。

## 2. 目标架构

### 2.1 窗口模型

单窗口、单文档（对齐 Web）。客户端装饰，用 `TitleBar` 把品牌/面包屑/保存态放进标题栏：

- `WindowOptions { window_bounds: centered(1280×800), window_min_size: 880×600, app_id:"com.moji.notes", ..TitleBar::window_options() }`（`crates/component/src/title_bar.rs:84`；同类写法 `examples/tig/src/main.rs:92-100`）。
- `gpui_kit::open_window` 自动套 `Root`，获得 Dialog/Sheet/Notification/Popup 层（`crates/kit/src/lib.rs:181-198`；`crates/component/src/lib.rs:102`）。
- 关窗拦截：`window.on_window_should_close(cx, ...)` 在 dirty 时返回 `false`，先异步 flush 再 `remove_window()`（`website/zh-CN/docs/multi-window.md:143-158`）；单实例/深链接需应用自研（§9 R12）。

### 2.2 视图树

```text
AppRoot (Render; 持有 store/焦点/自动保存)
├── TitleBar                      品牌 + 面包屑 + 保存态 + 窗口按钮
├── h_flex
│   ├── SidebarShell  [280px 可拖拽]
│   │   ├── Brand / Button 新建 + Kbd / Input 搜索
│   │   └── 分组标题 + NoteList (ListState<NoteListDelegate>) + Footer(Agent API/存储状态)
│   └── v_flex
│       ├── Toolbar: ToggleGroup(编辑/分屏/预览) + Pin/刷新/导入/导出
│       ├── Alert (仅 error)
│       ├── h_flex: EditorPane(标题 + 格式化条 + Textarea) | PreviewPane(TextView)
│       └── StatusBar
└── Root 层: Dialog (Agent API) / AlertDialog (删除确认) / Notification
```

### 2.3 Entity 设计（对照 `useNotes`）

| Web 状态 | 桌面 Entity/字段 | 说明 |
| --- | --- | --- |
| `notes` | `NotesStore.notes: Vec<Note>` | 单一 `sort_notes` |
| `currentNote` | `NotesStore.current: Option<Note>` | 与 draft 同步 |
| `query` | `NotesStore.query` + `search_input: Entity<InputState>` | 输入事件 → 220ms 防抖 |
| `isLoading`/`isNoteLoading`/`isRefreshing` | `loading`/`switching`/`refreshing: bool` | 骨架/遮罩/按钮禁用 |
| `saveState` | `save: SaveState{Saved,Unsaved,Saving,Failed}` | 四态文案 |
| `error` | `error: Option<SharedString>` | `Alert::error().banner()` |
| `needsAuth` | `needs_auth: bool` | 打开 API 弹窗 |
| 编辑缓冲 | `editor: Entity<TextareaState>`、`title_input: Entity<InputState>` | `InputEvent::Change` 驱动 |
| 预览 | `preview: Entity<TextViewState>` | 防抖后 `set_text` |

`NotesStore`（数据 + 自动保存）与 `AppRoot`（布局 + 焦点 + 弹窗编排）分开，避免巨型 Entity。

### 2.4 自动保存策略（Rust 版）

完全复刻修订号协议，把回调换成 `Task`：

1. 每次 `Change`：`dirty_rev += 1`；更新 `draft`/`notes`；`save_state=Unsaved`；取消旧防抖 Task（drop 即取消，`website/zh-CN/docs/task.md` 开篇）；起 `smol::Timer::after(700ms)`。
2. `persist()` 单飞：已有 in-flight 则等待；快照 `(id,title,content,pinned,revision)`；后台 `repo.update(...)`。
3. 成功：若 `current.id == snapshot.id && dirty_rev == revision` → 回写 `updated_at`、`Saved`；否则 `Unsaved` 并 300ms 重试。
4. 失败：`Failed` + `error` + `push_notification`；保留 `dirty_rev` 待重试。
5. `Cmd+S` 循环 persist 到 `saved_rev == dirty_rev`；切换/新建/删除/关窗前必须 `flush()`，失败则中止并提示。
7. `smol::Timer::after` 见 `examples/system_monitor/src/main.rs:15,302`；`smol` 为工作区依赖（`Cargo.toml:109`），在 `cx.spawn` 前台任务里 await，DB I/O 走 `cx.background_spawn`。

### 2.5 Actions 与快捷键

用 `gpui_kit::actions!`（`crates/kit/src/lib.rs:53`）定义动作，启动时 `cx.bind_keys`（`website/zh-CN/docs/keybinding.md:13-65`）。跨平台按 `cx.platform_info().is_mac()` 选 `cmd`/`ctrl`（同文档 `:64`）。

| Action | macOS | Win/Linux | 上下文 | 行为 |
| --- | --- | --- | --- | --- |
| `NewNote` | cmd-n | ctrl-n | 全局 | flush → 新建 |
| `SaveNow` | cmd-s | ctrl-s | 全局/Input | 强制保存 |
| `FocusSearch` | cmd-f | ctrl-f | 全局 | 聚焦搜索 |
| `TogglePreview`/`ToggleTheme` | cmd-e / cmd-shift-l | ctrl-e / ctrl-shift-l | 全局 | 编辑/预览切换、亮/暗（新增） |
| `DeleteNote`/`RefreshNotes` | cmd-backspace / cmd-r | delete / ctrl-r | 列表焦点/全局 | 确认弹窗 / 刷新（新增） |
| `ImportMarkdown`/`ExportMarkdown` | cmd-o / cmd-shift-s | ctrl-o / ctrl-shift-s | 全局 | GPUI 文件对话框 + std::fs（新增） |
| `OpenApiDialog` | cmd-shift-a | ctrl-shift-a | 全局 | Agent API 弹窗 |
| 粗体/斜体 | cmd-b / cmd-i | ctrl-b / ctrl-i | Editor | 同 `Editor.tsx:93-109` |
| 撤销/重做 | cmd-z / cmd-shift-z | ctrl-z / ctrl-y | Input | 引擎内置（`crates/base/src/input/base/state.rs:306-328`） |

`InputBaseState` 自带 `"Input"` key context（`base/state.rs:163`）；应用快捷键与编辑冲突时让编辑器优先。

### 2.6 对话框、通知与状态栏

- **删除确认**：`window.open_alert_dialog`（`crates/component/src/window_ext.rs:102`）+ `AlertDialog`（`dialog/alert_dialog.rs:67`）：`new(cx)`（`:81`）、`title`（`:170`）、`description`（`:178`）、`ok_text`（`:211`）、`ok_variant(ButtonVariant::Danger)`（`:217`）、`show_cancel`（`:241`）、`on_ok`（`:304`）。
- **Agent API**：`window.open_dialog`（`window_ext.rs:75`）+ `Dialog`（`dialog/dialog.rs:314`）：`title`（`:405`）、`content`（`:396`）、`footer`（`:424`）、`button_props`（`:440`）、`on_ok`（`:465`）。
- **Toast**：`window.push_notification`（`window_ext.rs:118`）；`Notification::error/info/success`（`crates/component/src/notification.rs:203-234`）、`title`（`:250`）。
- **错误条**：`Alert::error(id,msg)`（`crates/component/src/alert.rs:112`）+ `.banner()`（`:81`）+ `.on_close`（`:93`）。
- **状态栏**：`StatusBar::new()`（`crates/component/src/status_bar.rs:42`）、`left`（`:52`）、`right`（`:58`），中间用 `ParentElement::child`。
- **保存态**：`TitleBar` 内 `h_flex`，图标随状态切换：`Spinner`（`spinner.rs:10`）或 `IconName::Check`。

### 2.7 主题、字体与图标

CSS 变量 → `ThemeColor` 字段（字段定义 `crates/component/src/theme/theme_color.rs`）：

| Web 变量 | 值 | Theme 字段 |
| --- | --- | --- |
| `--paper` | `#fffefa` | `background`（`:69`） |
| `--ink` | `#29352f` | `foreground`（`:167`） |
| `--accent` / `--accent-dark` | `#285b4b` / `#1d473b` | `primary`（`:205`）/ `primary_hover` |
| `--accent-soft` | `#e5eee8` | `secondary`（`:223`）、`selection`（`:231`） |
| `--sidebar` / 侧栏文字 / 边框 | `#f2f4ee` / `#3c4740` / `#dde2d9` | `sidebar`（`:233`）/ `sidebar_foreground`（`:241`）/ `sidebar_border`（`:239`） |
| `--border` | `#e2e6de` | `border`（`:71`） |
| `--muted` / `--faint` | `#7a847d` / `#a4aca5` | `muted_foreground`（`:199`）/ `muted`（`:197`） |
| `--danger` | `#b24c44` | `danger`（`:151`）、`button_danger` |
| 工具栏/状态栏底 | `#fbfcf8` / `#f8f9f5` | `title_bar`（`:297`）/ `status_bar`（`:301`） |

实施：`Theme::update(cx, |theme| { theme.colors.primary = ...; })`（`theme/mod.rs:308`；自动同步 Base 投影并刷新窗口）。直接改 `Theme::global_mut`（`:271`）必须手动 `Theme::sync_base`（`:491`），见 `website/zh-CN/docs/coding-guides.md:320`。亮/暗：`Theme::change(ThemeMode::Dark, Some(window), cx)`（`:408`；`ThemeMode` 在 `:835`；示例 `examples/tig/src/app.rs:141`）。

字体：`theme.font_family`/`font_size`/`mono_font_family`/`mono_font_size`（`theme/mod.rs:181-198`）。中文缺字是真实风险：默认 `.SystemUIFont` 在 Linux 可能是 DejaVu，需按平台挑 `PingFang SC`/`Microsoft YaHei`/`Noto Sans CJK SC`，或内置 Noto Sans SC 子集；注册用 `cx.text_system().add_fonts(...)`，且必须在 `open_window` 之前（`website/docs/fonts.md:1-160`）。

图标：默认 `Assets` 只含 106 个组件图标（`crates/assets/default-icons.txt`），**不含** pin/trash/upload/download/key-round/clipboard/bold/italic/strikethrough/heading-2/quote/list/list-todo/link/code/square-code。必须改用 `AllAssets`（全量 1818 个，`crates/assets/src/lib.rs:41`）或自建 `icon_assets!` 子集（`:71`）。初版用 `AllAssets`，打包前裁剪。

### 2.8 模块划分（与 `desktop/` 骨架对齐）

骨架已有 `NotesRepo`/`Note`（`desktop/src/model.rs:11-90`）与根视图 `NotesApp`（`desktop/src/app.rs:40`），但数据契约与 Web 不符，入口也尚未用 `TitleBar`/自定义资产（`desktop/src/main.rs:20-56`），先修：

| 骨架 | 真实契约 | 修正 |
| --- | --- | --- |
| `id: u64` | UUID 字符串（`server/db.ts:109`） | `id: String` |
| `updated_at: u64` | ISO-8601 UTC 字符串 | `updated_at: String` |
| 空标题「无标题笔记」（`model.rs:33-40`） | 「未命名笔记」 | 改文案 |
| `RestRepo` 用 `PUT`、直接反序列化 `Vec<NoteDto>`（`model.rs:266-310`） | `PATCH`，响应包 `{note}`/`{notes,total}` | 按真实契约重写 |

```text
desktop/src/
├── main.rs      // 入口、资产、字体、主题、键绑定
├── app.rs       // NotesApp 根视图：布局 + 焦点 + 弹窗编排
├── actions.rs   // actions! 定义
├── theme.rs     // 墨记自定义 Theme
├── model.rs     // Note/NoteInput/NotesRepo（保持骨架命名）
├── store.rs     // NotesStore：Entity + 自动保存状态
├── autosave.rs  // 修订号/防抖/单飞/flush
├── repo/{mod,sqlite,rest}.rs
├── markdown.rs  // 预览构建、图片/链接策略
├── views/{sidebar,note_list,toolbar,editor,preview,status_bar}.rs
└── dialogs/{api,confirm}.rs
```

## 3. 功能映射表

图例：✅ 直接可用；⚠️ 有差异/需自研；🔴 缺口。API 均带 `file:line`。

### 3.1 外壳、窗口与布局

| 墨记功能 | gpui-kit 组件/API | Rust 实现要点 | 差异 |
| --- | --- | --- | --- |
| 应用启动 | `application()`（`crates/kit/src/lib.rs:200`）、`init`（`:207`）、`open_window`（`:181`） | 注册资产/字体 → init → 开窗 → `cx.activate(true)` | ✅ |
| 标题栏（品牌+面包屑+保存态） | `TitleBar::new()`（`title_bar.rs:53`）、`window_options`（`:84`） | 合并 Web 的 brand 与 toolbar 首行 | ⚠️ 布局合并 |
| 侧栏宽度可拖拽 | `h_resizable`（`resizable.rs:29`）+ `resizable_panel().size(px(280.))`（`crates/base/src/resizable/mod.rs:29`，`panel.rs:282`） | 240–360px，宽持久化到配置 | ✅ 新增 |
| 主体两栏/滚动 | `h_flex()`（`crates/base/src/styled.rs:38`）、`v_flex()`（`:46`）、`overflow_y_scroll()` + `ScrollHandle` | 编辑/预览各 `flex_1().min_w_0()`，列表与预览各自滚动 | ✅ |
| 最小窗口 | `WindowOptions.window_min_size`（`examples/tig/src/main.rs:94`） | 880×600 | ✅ |
| 关窗确认 | `window.on_window_should_close`（`website/zh-CN/docs/multi-window.md:143`） | dirty 返回 false → flush → `remove_window()` | ✅ 新增 |

### 3.2 品牌、侧栏与笔记列表

| 墨记功能 | gpui-kit 组件/API | Rust 实现要点 | 差异 |
| --- | --- | --- | --- |
| 品牌块 | `h_flex` + `Icon::new(IconName::BookOpenText)`（`icon.rs:136`、`Sizable` `:253`）+ 两行 div | 39px 圆角方块 `primary` 底；衬线标题 | ✅ |
| 新建按钮 + ⌘N | `Button::new().primary().label().icon()`（`button/button.rs:250,382,408`）+ `Kbd::new`（`kbd.rs:33,107`） | 高 43px；右侧 kbd | ✅ |
| 搜索框 | `Input::new(&state)`（`input/input.rs:235`）+ `.prefix(Icon)`（`:298`）+ `.cleanable(true)`（`:339`） | `InputState::new`（`base/state.rs:12913`）、placeholder（`:1235`） | ⚠️ 无 `type=search` 语义 |
| 搜索防抖 220ms | `cx.spawn` + `smol::Timer::after`（`examples/system_monitor/src/main.rs:302`） | 每次 change 取消旧 Task | ⚠️ 需显式取消 |
| 笔记列表 | `ListState::new`（`list/list.rs:104`）+ `List::new`（`:751`）+ `ListDelegate`（`delegate.rs:10,35,42`） | `render_item` 返回 `ListItem`；选中 `selected(ix)`（`list_item.rs:79`） | ✅ |
| 固定行高简化 | GPUI `uniform_list`（`examples/tig/src/app.rs:569,927`） | 行高固定 84px 时更省事 | ⚠️ 与 List 二选一 |
| 笔记项 | `ListItem`（`list_item.rs:27,46`）+ `v_flex`/`h_flex` | 标题 truncate；摘要 2 行；时间 9px | ✅ |
| 置顶 / 删除图标 | `Icon::new(IconName::Pin/Trash)` | hover 显现用 `on_hover` 状态 | ⚠️ 默认图标集无 |
| 列表空状态/骨架 | `Empty`（`empty.rs:14`，`header` `:89-120`）；`Skeleton`（`skeleton.rs:10,17`）或 `render_loading`（`delegate.rs:110`） | 区分「无笔记/无搜索结果」 | ✅ |
| 侧栏底部 Agent 入口 | `Button.ghost()` + `Tag`（`tag.rs:146-171`） | REST 徽标 | ✅ |
| 移动抽屉 | 无 | 不做，桌面最小宽兜底 | 🔴 不适用 |

### 3.3 编辑器

| 墨记功能 | gpui-kit 组件/API | Rust 实现要点 | 差异 |
| --- | --- | --- | --- |
| 正文 | `TextareaState::new`（`base/state.rs:13141`）+ `Textarea::new`（`input/textarea.rs:70`） | placeholder/default_value/bordered(false) | ✅ 不用 Editor |
| 标题 | `InputState::new` + `Input::new().h(px(48.)).bordered(false)`（`input.rs:315,327`） | change 时 `chars().count()>200` 截断回写 | ⚠️ 无 maxLength |
| 行数 | `TextareaState::text()` → `Rope`（`base/state.rs:1687`），`len_lines()` | 面板标题右侧 | ✅ |
| 格式化条 | `Button.ghost().small().icon()` + `Separator::vertical()`（`separator.rs:28`） | 10 个按钮分组 | ⚠️ 图标缺省 |
| 包裹型格式化 | `selected_range()`（`base/state.rs:3627`）、`replace`（`:1369`）、`set_selected_range`（`:3651`） | 无选中用占位词；替换后重设选区并 focus（`:1740`） | ✅ |
| 行前缀格式化 | 同上 + 自行按 `\n` 找块边界 | H2/引用/无序/任务/缩进 | ✅ |
| 快捷键 | `KeyBinding` + `on_action`（`website/zh-CN/docs/keybinding.md:13-65`） | Editor 外层 `.key_context("Editor")` | ✅ |
| 中文 IME | `EntityInputHandler`（`base/state.rs:4624`）、`marked_text_range`（`:4682`）、`replace_text_in_range`（`:4700`） | 无需额外代码，必须真机测试 | ⚠️ 风险项 |
| 软换行/字体 | `soft_wrap` 默认 true（`base/state.rs:985,13088`）；`theme.mono_font_family/size`（`theme/mod.rs:196-198`） | 正文 mono 13px/行高 25px | ✅ |
| 1MB 正文 | 官方示例 10,000 行中文 ≈1MB 驱动 Textarea（`examples/large-text/src/main.rs:20-31`） | 单段文本、不逐行拆 Entity | ⚠️ 需基准 |

### 3.4 Markdown 预览

| 墨记功能 | gpui-kit 组件/API | Rust 实现要点 | 差异 |
| --- | --- | --- | --- |
| 渲染 | `TextView::markdown`（`text/compat.rs:68`）或 `TextView::new(&TextViewState)`（`:58`） | 复用状态以保留后台解析 | ✅ |
| GFM 表格/任务列表/自动链接 | `ParseOptions::gfm()`（`base/src/text/markdown_ext.rs:457-458`） | 默认即 GFM | ✅ |
| 单换行 `<br>` | 无 `breaks` 选项 | CommonMark 段落合并 | ⚠️ 与 Web 差异，产品确认 |
| HTML 片段 | html5ever → 原生元素（`base/src/text/format/html.rs:95`），`script/style` 丢弃（`:686`） | 无 JS 执行 | ⚠️ 安全模型不同，§5.4 |
| 链接 | 默认 `cx.open_url`（`base/src/text/text_view.rs:213`）；可 `on_link_click`（`compat.rs:181`） | 建议加协议白名单 | ⚠️ |
| 空正文 | `Empty`（`empty.rs:14`） | 占位文案 | ✅ |
| 样式 | `TextViewStyle::inline_code/code_block/table`（`text/style.rs:33,42-56,119-147`） | 沿用 Web 配色 | ✅ |
| 代码块高亮 | 开 `syntect` feature，主题默认高亮器（`text/mod.rs:74-79,131-145`；feature `Cargo.toml:39`） | 无需应用代码 | ✅ 新增 |
| 代码块复制 | `code_block_actions`（`compat.rs:163`）+ `Clipboard`（`clipboard.rs:16,37,81`） | 可选新增 | ✅ |
| 图片 | `TextView::image_source`（`compat.rs:94`） | 相对路径 → 数据目录；远程图需协议策略 | 🔴/⚠️ 见 §5.4 |
| 大文档实时预览 | `TextViewState::set_text`（`base/src/text/state.rs:340`）：≤4KiB 同步、>4KiB 后台（`:46,543-591`） | 预览防抖 120–250ms | ⚠️ 需防抖 |

### 3.5 工具栏、状态栏

| 墨记功能 | gpui-kit 组件/API | Rust 实现要点 | 差异 |
| --- | --- | --- | --- |
| 编辑/分屏/预览 | `Toggle::new(...).checked`（`button/toggle.rs:35,51,101`）+ `ToggleGroup::new().segmented().single()`（`:231,245,288,299`） | 三选一 | ✅ |
| 保存态 | `h_flex` + `Spinner`（`spinner.rs:10`）/`Icon` | 四态映射 | ✅ |
| Pin/刷新/导入/导出 | `Button.ghost().icon(...)`、`.disabled()`、`.selected()`（`button.rs:571`） | 刷新可先只禁用不旋转 | ⚠️ 旋转动画自写 |
| 文件打开/保存 | base/component 无封装，但 GPUI 核心有（经 `gpui_kit::*` 再导出，`crates/kit/src/lib.rs:101`） | `cx.prompt_for_paths(PathPromptOptions{..})` / `cx.prompt_for_new_path(&dir, Some("x.md"))`，oneshot 在 `cx.spawn_in` 里 await，再 `std::fs` 读写（`examples/markdown/src/main.rs:1380`、`crates/story/src/stories/data_table_story.rs:1258`） | ✅ 非缺口；无 XDG portal 的 Linux 可选用 `rfd` 兜底 |
| 字数统计 | `Rope` 遍历去空白字符 | 与 `App.tsx:128` 一致 | ✅ |
| 状态栏 | `StatusBar`（`status_bar.rs:42,52,58`） | 三栏 | ✅ |
| 错误条 | `Alert::error().banner().on_close()`（`alert.rs:112,81,93`） | 关闭清 error | ✅ |

### 3.6 对话框

| 墨记功能 | gpui-kit 组件/API | Rust 实现要点 | 差异 |
| --- | --- | --- | --- |
| API 弹窗骨架 | `open_dialog`（`window_ext.rs:75`）+ `Dialog::new(cx)`（`dialog/dialog.rs:366`）、`title/content/footer`（`:405,396,424`） | 构建器可能重建，Token Input 须在闭包外创建 | ⚠️ 生命周期见 `window_ext.rs:47-52` |
| 基础地址 | 应用配置字符串 | 内嵌服务时 `127.0.0.1:<port>/api` | ⚠️ 展示真实端口 |
| 复制端点/curl | `Clipboard::new(...).value(...)`（`clipboard.rs:16,37,81`）、`on_copied`（`:98`） | 复制后 1.6s 变 Check | ✅ |
| curl/端点清单 | 等宽 div 或 `TextView`；`Tag`（`tag.rs:146-171`）标方法 + 等宽路径 | 沿用 Web 配色 | ✅ |
| OpenAPI 外链 | `Link::new().href()`（`link.rs:10,21,33`）或 `cx.open_url`（`website/zh-CN/docs/context.md:39-49`） | 系统浏览器 | ✅ |
| Token 密码框 | `InputState::masked(true)`（`base/state.rs:12937`）+ `.mask_toggle()`（`input.rs:345`）、`.content_type(InputContentType::Password)`（`:354`） | 掩码下 Copy/Cut 禁用 | ✅ |
| 保存并验证 | `Button.loading(true)`（`button.rs:454`）+ 异步校验 | 失败显示消息 | ✅ |
| 401 自动弹窗 | `needs_auth` 边沿检测 | false→true 才开 | ⚠️ |
| 删除确认 | `open_alert_dialog`（`window_ext.rs:102`）+ `AlertDialog`（`alert_dialog.rs:67,81,170,178,211,217,241,304`） | 异步删除需 `close_dialog` | ⚠️ |
| Esc/遮罩关闭 | `Dialog.keyboard(true)`（`dialog.rs:542`）、`overlay_closable(true)`（`:536`） | 默认覆盖 | ✅ |

### 3.7 主题与平台集成

| 墨记功能 | gpui-kit 组件/API | 说明 | 差异 |
| --- | --- | --- | --- |
| 亮色主题 | `Theme::update`（`theme/mod.rs:308`） | 按 §2.7 映射 | ✅ |
| 暗色/跟随系统 | `Theme::change`（`:408）、`ThemeMode`（`:835`） | 新增能力 | ✅ 新增 |
| 圆角/阴影 | `theme.radius`/`radius_lg`（`:200-205`） | 9/15px | ✅ |
| Toast | `push_notification`（`window_ext.rs:118`）+ `Notification`（`notification.rs:203-234`） | 保存失败/导入成功 | ✅ 新增 |
| 系统通知 | `Notification::system()`（`notification.rs:306`） | 需 `set_app_identity`，macOS 需 `.app` | ⚠️ 可选 |
| 减少动效 | `crates/base/src/reduce_motion.rs` | 跟随系统 | ✅ |
| 无障碍 | AccessKit 内建；补 `accessibility_label`（`input.rs:288-298`） | 按钮/列表逐个补 | ⚠️ |

### 3.8 缺口与自研清单

| 缺口 | 影响 | 方案 | 工作量 |
| --- | --- | --- | --- |
| SQLite 封装 | 方案 B | `rusqlite`（`bundled`）或 `sqlx`；§4.4 | 1–2 人日 |
| HTTP 客户端 | 方案 A / Agent API | `ureq`（阻塞跑在 `background_spawn`）或 `reqwest`；Kit 无封装 | 0.5 人日 |
| 钥匙串/数据目录 | Token 安全、库/配置路径 | `keyring`（Linux 无 Secret Service 回退 0600 文件）；`directories` crate + `MOJI_DATA_DIR` 覆盖 | 0.7 人日 |
| 自动更新 | 分发 | Kit 不提供；`self_update` 仅适合可写单文件（`website/docs/auto-update.md:1-82`） | 1–2 人日 |
| 单实例/图标签名 | 双写、分发 | 文件锁 + IPC；自备 `.icns`/`.ico`；macOS 签名公证（`website/docs/packaging.md:45-80`） | 1.5 人日+证书 |

## 4. 数据层决策：Express REST vs 内嵌 SQLite

### 4.1 关键事实

1. 数据本来就在 SQLite：`data/notes.db`，WAL，schema 见 `server/db.ts:23-34`；Express 只是 HTTP 外壳。
2. gpui-kit 不提供 SQLite：`crates/base/src` 无 storage/db 模块，`Cargo.toml`/`Cargo.lock` 无 `rusqlite`/`sqlx`（逐项检索）。
3. gpui-kit 不提供应用级 HTTP 封装：只有内部 `gpui-pre-reqwest` 依赖（`Cargo.toml:79-89`）。
4. 钥匙串/数据目录/自动更新也不提供（§3.8；文件对话框由 GPUI 核心提供，见 §3.5），与数据层正交，但 B 需要更多系统集成。Agent 当前走 `http://host:3001/api`，与 Web 共享 DB（README「Agent REST API」节）。

### 4.2 方案对比

| 维度 | A：保留 Express REST | B：内嵌 SQLite（+ 可选本地 REST） |
| --- | --- | --- |
| 运行时/打包 | 需 Node 22 + npm + 服务进程；包体需带 Node 或要求用户装 | 单二进制，只多 1–2MB SQLite |
| 启动/离线 | 先起服务再起 UI；端口占用/僵尸进程；可离线但依赖进程 | 直接开窗，天然离线 |
| 延迟 | 本机一次 HTTP 往返（~0.3–2ms，可忽略） | 直接写库（<0.2ms） |
| 数据迁移 | 零迁移 | 同一份 DB 直接打开；需处理旧路径 |
| Agent API | 天然保留 | 需内嵌 HTTP 才保留 |
| Token | 必需（HTTP 暴露面） | 仅本地服务需要，可默认关闭 |
| 并发一致性 | 服务端单写者 | 应用唯一写者，更简单；同时跑 Node 会双写（须禁止） |
| 维护成本 | 两套运行时、双语言 | 单语言单进程 |

### 4.3 推荐：B+

**推荐方案 B，并保留可选的「内嵌本地 REST」兼容层（B+）**：

1. 单用户桌面无多端并发；REST 只是进程间中间层，桌面端无保留必要。
2. 去掉 Node 后安装/启动/崩溃恢复/离线全面简化，这正是原生移植的主要收益。
3. Agent 是产品叙事，不能砍：应用内起只监听 `127.0.0.1` 的最小 HTTP 服务（`axum`/`tiny_http`），复用 5 个端点、Bearer Token、`/api/openapi.json`、错误体；DB 仍由应用唯一写入。Node 降级为旧部署兼容。
4. 过渡期（Phase 2）先用 A 跑通 UI 合理：`NotesRepo`（`desktop/src/model.rs:77-90`）隔离实现，之后换 `SqliteRepo` 不动 UI；**正式发布不依赖 Node**。若必须与 Web 并行共享实例，则退化为 A+，需解决端口发现、Token 分发与双端并发编辑冲突（`refresh` 会覆盖本地，`useNotes.ts:227-254`）。

判定：验收要求「双击即用、离线、Agent 仍可用」→ B+；要求「与现有 Web 共享实例、零迁移、最快上线」→ A（B 作为 v2）。

### 4.4 SQLite 落地

- 依赖：`rusqlite = { version = "0.32", features = ["bundled"] }`；`Arc<Mutex<Connection>>` 或专用 DB 线程 + channel。`Connection: Send`，加 `Mutex` 可跨线程；**不在 UI 线程做长查询**，统一 `cx.background_spawn`。
- 打开：`journal_mode=WAL; foreign_keys=ON; busy_timeout=5000;`，与现有库兼容（`server/db.ts:21-22`）。
- Schema 不变（`notes` 五列 + 索引），加 `PRAGMA user_version=1` 作迁移锚点。
- 写入：`id = uuid v4`；`updated_at = chrono::Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)`（对齐 `toISOString()`）。
- 读取：`ORDER BY pinned DESC, updated_at DESC`；搜索 `WHERE title LIKE ?1 OR content LIKE ?1`，`%`/`_` 需转义（Web 未转义，可顺带修）。
- 排序单一来源：SQL 排序后内存不再排；不要保留两份。
- 时间展示：移植 `formatUpdatedAt`（`Sidebar.tsx:28-37`）：<1 分钟「刚刚」、<1 小时「N 分钟前」、当天「HH:mm」、更早「M月D日」。
- 备份/迁移：退出前 `PRAGMA wal_checkpoint(TRUNCATE)` 并提供「复制数据库」；首启检测 `MOJI_DATA_DIR/notes.db`，不存在则依次找仓库 `data/notes.db`、`$XDG_DATA_HOME/moji/notes.db`，直接打开即完成。

### 4.5 Token 与配置存储

| 方案 | 优点 | 缺点 | 建议 |
| --- | --- | --- | --- |
| `localStorage` | 简单 | 桌面端无 | 删除 |
| `config.json`（0600） | 零依赖跨平台 | 明文；备份会带走 | **默认**（仅本机服务时风险可接受） |
| 系统钥匙串 | 系统加密 | Linux 可能无 Secret Service | 可选：有则用，失败回退文件 |

配置存 `{ api_token, api_port, theme, window_bounds, sidebar_width, editor_mode }`，Unix `chmod 0600`；服务默认只绑 `127.0.0.1`，`0.0.0.0` 作为显式开关。保留 Web「留空可清除」语义（`ApiDialog.tsx:113`）。

### 4.6 `NotesRepo` 接口（建议扩展）

```rust
pub struct NoteError { pub code: NoteErrorCode, pub message: String }
pub enum NoteErrorCode { Network, Unauthorized, NotFound, Validation, Storage, Unknown }

pub trait NotesRepo: Send + 'static {
    fn list(&self, query: &str) -> Result<Vec<Note>, NoteError>;
    fn get(&self, id: &str) -> Result<Note, NoteError>;
    fn create(&self, input: NoteInput) -> Result<Note, NoteError>;
    fn update(&self, id: &str, input: NoteInput) -> Result<Note, NoteError>;
    fn delete(&self, id: &str) -> Result<(), NoteError>;
}
```

与原骨架差异：`&self`（内部 Mutex/连接池）、`Result`（REST 要映射 401/404）、`id: &str`。`NoteInput` 三字段可选，对齐 `PATCH`。

### 4.7 迁移步骤（B）

1. Phase 2 实现 `RestRepo`（现有 Express 当后端）验证 UI 全链路，不改库。
2. Phase 3 实现 `SqliteRepo`，同一份 `data/notes.db` 打开，做「双跑对比」：列表顺序、更新时间、空标题逐字段一致。
3. 默认切 `SqliteRepo`，`RestRepo` 保留 feature flag（`--features rest`）联调用。
4. 加内嵌 REST（Agent 兼容），复用 `NotesRepo`，`openapi.json` 为静态资源，Token 常量时间比较（对齐 `server/auth.ts:15-17`）。
5. 删除 Node 依赖，README 改写启动方式。

## 5. Markdown 预览深挖

### 5.1 能力对照

| 能力 | marked + DOMPurify | gpui-kit `TextView` | 结论 |
| --- | --- | --- | --- |
| CommonMark/GFM | ✅ | ✅ `ParseOptions::gfm()`（`markdown_ext.rs:457`） | 等价 |
| 表格/任务列表/自动链接/删除线 | ✅ | ✅（渲染在 `base/src/text/node.rs`，样式 `text/style.rs:42-56`） | 等价；宽表需验证 |
| 任务框可点击 | 否（disabled） | 渲染但 component 未转发 `on_task_toggle`（base 有，`text_view.rs:590`） | 与 Web 一致 |
| 内嵌 HTML | DOMPurify 白名单 | html5ever→原生元素，`script/style` 丢弃（`format/html.rs:686`） | 语义不同，§5.4 |
| 数学公式 | 无 | 解析层启用 math（`markdown_ext.rs:461-465`），无内置渲染器 | 缺口，可选不做 |
| 语法高亮 | 无 | `syntect`/`tree-sitter` feature + 主题高亮器 | 桌面更强 |
| 复制代码按钮 | 无 | `code_block_actions`（`compat.rs:163`） | 可选新增 |

### 5.2 GFM 表格、任务列表、代码块

- 表格：内部按行渲染，宽表在自身容器横向滚动；样式用 `TextViewStyle::table/table_head/table_cell` 覆盖，沿用 Web 的 `#ebefe7` 表头、`#dfe5db` 边框、偶数行 `#f2f4ee`。
- 任务列表：渲染器直接画 checkbox；不挂 `on_task_toggle` 即与 Web 一样不可点。
- 代码块：`TextViewStyle::code_block` 设深色底（`#263b32`）/圆角 9px；开 `syntect` 自动上色。
- 行内代码用 `inline_code` 配 `#e9eee6` 底 + `#3f6253` 字。

### 5.3 语法高亮选型

| 选项 | 体积 | 覆盖 | 适用 |
| --- | --- | --- | --- |
| `syntect`（`crates/kit/Cargo.toml:39`） | 几 MB，~200 语言 | 代码块足够 | **推荐** |
| `tree-sitter` + 语言（`:36,40`） | 每语法独立、更大 | 语法树/折叠/LSP | 过重，仅源码高亮才选 |

决策：开 `syntect`，不开 `tree-sitter`；后续要做 Markdown 源码高亮再加 `tree-sitter-markdown`，两者不冲突。

### 5.4 安全模型（与 DOMPurify 不同，需重新评估）

- 桌面端没有浏览器文档上下文：`<script>` 不执行、`<style>` 不注入，`format/html.rs:686` 明确丢弃。**XSS 面基本消失**。
- 仍需关注：
  1. 链接：`javascript:` 不会执行，但 `file://`/`smb://` 会交给系统打开。`on_link_click` 只放行 `http/https/mailto`，其余复制并提示。
  2. 图片：`img src` 会被加载（`format/html.rs:533-560`），远程图产生网络请求。`image_source` 只放行 `http/https/data:` 与白名单目录，避免「打开笔记即向外发请求」。
  3. 节点上限：超大嵌套 HTML 造成布局开销，限制节点数（如 5 万），超限降级纯文本警告。
- 结论：**不移植 DOMPurify**；用「链接/图片协议白名单 + 节点上限」替代，登记为风险（§9 R14）。

### 5.5 大文档性能与流式

- `TextViewState` 是「小文本同步、大文本后台」：全文替换 ≤4KiB 同步（`state.rs:543`，常量 `:46`），>4KiB 送后台线程并合入（`:560-591`）。因此**预览必须复用 `TextViewState`**，不要每帧 `TextView::markdown(...)` 重新解析。
- 渲染虚拟化：`list_state()`（`state.rs:849`）按块虚拟滚动；1MB 笔记编辑时 120–250ms 防抖后 `set_text`，预览仅在分屏模式开启。
- 验收基准：1MB 中文 Markdown 分屏连续输入 30 秒，帧 ≥30fps，保存不丢修订。

## 6. 编辑器深挖

### 6.1 `Textarea` vs `Editor`

| 维度 | `Textarea` | `Editor` | 适配 |
| --- | --- | --- | --- |
| 定位 | 普通多行文本 | 源码编辑器：行号/折叠/语法高亮，面向 ~50K 行代码（`base/state.rs:13201-13218`） | Textarea |
| 默认外观 | 无行号/折叠 | 行号、折叠默认开（`:13210-13218`） | Textarea |
| 软换行 | 默认 true（`:985`） | 默认 true，但行号+折叠不适合笔记 | Textarea |
| Markdown 辅助 | 无（自实现格式化） | 可挂 `language("markdown")` | 可选源码模式 |
| 中文 IME | 同一引擎（`:4624`） | 同一引擎 | 平手 |

结论：正文用 `Textarea`；后续可加「Markdown 源码高亮模式」用 `Editor`，与 `draft` 双向同步并处理光标映射。

### 6.2 中文输入法（必须实测）

- 引擎实现 `EntityInputHandler`（`base/state.rs:4624`）、`marked_text_range`（`:4682`）、`replace_text_in_range`（`:4700`），支持预编辑串。
- 风险：候选窗位置依赖光标几何；GPUI 在 Linux/Wayland 下 IME 行为与 Chromium 不同。验收：macOS 拼音、Windows 微软拼音、Linux fcitx5 输入「你好，世界」，候选窗跟随、上屏不丢字、Esc 取消不插入。
- 不用 `Editor` 语法树，IME 与高亮无耦合，风险更低。

### 6.3 撤销/重做

- 引擎内置 `UndoManager`（`base/src/input/base/undo_manager.rs:66`），默认键位随平台（`base/state.rs:306-328`）；应用层不要再绑 `cmd-z`，保证焦点在 Textarea/Input（自带 `"Input"` context，`:163`）。
- 格式化批量替换会作为一次编辑进撤销栈（走统一 `replace`，`:1369`），符合预期。

### 6.4 字体、行高、软换行

- 正文：`theme.mono_font_family` 13px、行高 25px、`soft_wrap(true)`。
- 标题：`theme.font_family` 27–31px、字重 600、中文衬线 Noto Serif SC。
- 行高/字号比 ~1.9（Web 1.95），用 `.line_height(px(25.))`；软换行对代码块/表格不友好，但笔记阅读优先，保持开。

### 6.5 格式化工具栏要点

避开「重渲染读旧值」：动作在同一次 `update` 里读 `selected_range()` 与全文（`base/state.rs:3627,1687`），`replace` + `set_selected_range` + `focus()`（`:1740`）。插入占位词时选中占位词（Web 行为，`Editor.tsx:70-84`）。

### 6.6 1MB 正文性能预算

| 操作 | 桌面预期 | 风险 |
| --- | --- | --- |
| 输入单字符 / 700ms 后保存 | 即时（增量编辑）；SQLite `UPDATE` 1MB ~1–3ms | 低 |
| 预览重解析 | >4KiB 走后台解析（`state.rs:543`） | 中（后台排队） |
| 列表摘要 | 仅在保存成功/切换时算 | 低 |
| 字数统计 | 节流 200ms 或保存时算 | 低 |

## 7. 分阶段实施计划

### 7.1 目标项目树与依赖

```text
notes/
├── docs/gpui-kit/05-porting-moji.md
├── desktop/                       # 新增 Rust 应用（已有骨架）
│   ├── Cargo.toml
│   ├── assets/{fonts,icons}/      # 字体、图标
│   ├── src/                       # 见 §2.8
│   └── tests/                     # store/UI 测试
├── data/notes.db                  # 旧数据，首启迁移
└── (Web/ 原样保留，冻结)
```

```toml
[dependencies]
gpui-kit = { path = "../../gpui-kit/crates/kit", features = ["syntect"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
rusqlite = { version = "0.32", features = ["bundled"] }
uuid = { version = "1", features = ["v4"] }
chrono = { version = "0.4", features = ["serde"] }
# rfd = "0.15"   # 可选：仅无 XDG portal 的 Linux 作文件对话框兜底
directories = "6"
smol = "2"
# 过渡期/内嵌 Agent API：ureq / axum / tiny_http
```

### 7.2 Phase 0：脚手架（0.5–1 人日）

- 文件/任务：`Cargo.toml`、`main.rs`、`theme.rs`、`actions.rs`；依赖、`AllAssets`、字体注册、墨记配色、`TitleBar::window_options`、关窗拦截占位、快捷键空绑定。
- 验收：`cargo run` 出现 1280×800 窗口，标题栏可拖拽与双击最大化，品牌色正确，`cargo clippy` 无 warning。

### 7.3 Phase 1：静态 UI（2–3 人日）

- 文件/任务：`views/*`、`app.rs`；三栏 + 列表 + 标题 + Textarea + 预览 + 状态栏，视图切换，空状态/骨架/错误条。
- 验收：与 Web 截图比例误差 ≤8%；选中态/置顶/摘要 2 行正确；拖动分隔条生效；空状态可新建。

### 7.4 Phase 2：数据层 + REST（2–3 人日）

- 文件/任务：`model.rs`（修正 id/时间/文案）、`repo/rest.rs`、`store.rs`；HTTP 实现 `NotesRepo`（`PATCH`/信封/Bearer/错误映射）、列表/选择/新建/删除/刷新、最小 Token 弹窗。
- 验收：读到真实笔记；CRUD 全链路通；401 弹窗后恢复；服务未启动不崩溃。

### 7.5 Phase 3：CRUD + 自动保存 + 搜索 + 置顶（3–4 人日）

- 文件/任务：`autosave.rs`、`store.rs`、`views/note_list.rs`、`views/toolbar.rs`；修订号自动保存（700/300ms、单飞、flush）、`Cmd+S`、搜索防抖、置顶排序、字数/行数、四态、关窗拦截。
- 验收：停止输入 1 秒内落库；保存中再输入不丢字；搜索不重复请求；置顶重启生效；关窗先存后关。

### 7.6 Phase 4：对话框、Token、导入导出（1.5–2 人日）

- 文件/任务：`dialogs/api.rs`、`dialogs/confirm.rs`、`views/toolbar.rs`；删除确认、Agent API 弹窗（端点/curl/复制/Token/OpenAPI）、`prompt_for_paths`/`prompt_for_new_path` + `std::fs` 导入导出、错误通知。
- 验收：删除取消/确认行为正确；复制成功；md 导入标题剥离、超限提示；导出名清洗。

### 7.7 Phase 5：SQLite、主题、打包（3–4 人日）

- 文件/任务：`repo/sqlite.rs`、`theme.rs`、打包脚本；`SqliteRepo` 替换 REST、旧库迁移、暗色主题、`syntect` 高亮与代码块样式、图标/字体、三平台构建、README。
- 验收：REST/SQLite 逐字段一致；删除 Node 后全功能可用；暗色达 WCAG AA；三平台可启动。

### 7.8 工作量汇总

| Phase | 人日 | 关键不确定性 |
| --- | --- | --- |
| 0 脚手架 | 0.5–1 | 首次编译 10–20 分钟 |
| 1 静态 UI | 2–3 | 布局还原、图标缺失 |
| 2 数据/REST | 2–3 | HTTP 线程模型 |
| 3 CRUD/自动保存 | 3–4 | 修订号/flush 时序 |
| 4 对话框/导入导出 | 1.5–2 | 异步文件对话框接线 |
| 5 SQLite/主题/打包 | 3–4 | 打包/签名/字体许可 |
| **合计** | **12–17 人日** | Rust 新手 ×1.3–1.5 |

## 8. 打包与分发

gpui-kit 只提供 UI/行为层，**打包、签名、更新全部由应用负责**（`website/docs/packaging.md:9`：`cargo build --release` 只产生可执行文件）。

| 平台 | 产物 | 要点 |
| --- | --- | --- |
| macOS | `.app`（ZIP/DMG） | `Contents/MacOS` 放二进制、`Contents/Resources` 放 `.icns`/字体；`Info.plist` 写标识/可执行名/版本；Developer ID 签名 + hardened runtime + notarytool 公证 + staple（`packaging.md:45-80`） |
| Windows | ZIP（便携）或 Inno Setup | MSVC 工具链；安装器管快捷方式/卸载；先签 exe 再打包（`:82-130`） |
| Linux | `.tar.gz` / `.deb` | 需图形会话与 Vulkan 驱动；`install.sh` + `.desktop` + 256px 图标（`:132-230`） |

- 构建：`cargo build --release --locked`；工作区 release 已 `strip = "symbols"`（`Cargo.toml:180-182`），应用侧可加 `lto = "thin"`。
- 体积：gpui + 组件 + 全量图标 + 字体，估计 60–110MB（工作区注释：`gpui-shell` release 106MB→78MB，`Cargo.toml:178-181`）；`AllAssets` 换子集可省几 MB。
- 启动：字体注册必须在 `open_window` 前（`website/docs/fonts.md:121-128`）。自动更新：Kit 不提供；`self_update` 仅适合可写单文件便携版，`.app`/安装器/包管理器应由安装所有者更新（`website/docs/auto-update.md:9-20,66`）；首版只提供「检查更新」开下载页。

## 9. 风险登记

| # | 风险 | 概率/影响 | 缓解 |
| --- | --- | --- | --- |
| R1 | Rust/GPUI 学习曲线 | 高/中 | 熟手搭 Phase 0–1；限定本文 API；每阶段可运行验收 |
| R2 | GPUI 快照 API 不稳定（`gpui-pre=0.3.12`，`Cargo.toml:69`） | 中/高 | 锁 `Cargo.lock`；只走 `gpui_kit::*`，不碰内部 API |
| R3 | 组件缺口（钥匙串/SQLite/更新）、图标不全 | 高/中 | §3.8 清单；成熟 crate；Phase 0 先上 `AllAssets`、Phase 5 裁剪 |
| R4 | 中文 IME 候选窗/上屏异常 | 中/高 | 三平台真机测试；预留 2 人日；必要时上报上游 |
| R5 | CJK 字体缺失/回退错乱 | 中/中 | 探测系统字体 + 内置 Noto Sans SC 子集（注意许可） |
| R6 | 1MB 预览卡顿 | 中/中 | 复用 `TextViewState` 后台解析；防抖；基准测试 |
| R7 | 自动保存丢修订 | 中/高 | 严格复刻修订号协议；单飞+重试；覆盖「保存中继续输入」测试 |
| R8 | 数据迁移损坏旧库 | 低/高 | 只读打开旧库→复制→新库操作；WAL checkpoint；先备份 |
| R9 | Agent API 回归 | 中/高 | B+ 内嵌 axum 复用契约；保留 OpenAPI；curl 冒烟进 CI |
| R11 | 高 DPI/缩放模糊 | 低/中 | 原生逻辑像素；三平台 100%/150%/200% 截图验收 |
| R12 | 单实例/多开写库冲突、本地 REST 被拦截 | 中/高 | 单实例锁、禁止双写；只绑 127.0.0.1、端口可配、启动打印地址 |
| R14 | 与 Web 行为漂移（breaks/HTML/摘要）、无障碍不达标 | 中/中 | 建「行为差异清单」并在验收确认；逐个补 `accessibility_label`、测 Tab 顺序 |

## 10. 代码草图

> 固定 API 用法与模块边界，不是最终实现；gpui-kit 调用均来自 §3 已验证 API。骨架中根视图叫 `NotesApp`（`desktop/src/app.rs:40`），下文草图写作 `AppRoot`，实施时统一为一个名字。

### 10.1 入口

```rust
use std::borrow::Cow;
use gpui_kit::assets::AllAssets;
use gpui_kit::component::{TitleBar, Theme};
use gpui_kit::*;
fn main() {
    gpui_kit::application().with_assets(AllAssets).run(|cx| {
        gpui_kit::init(cx);
        cx.set_app_identity("com.moji.notes", "墨记");
        cx.text_system()
            .add_fonts(vec![Cow::Borrowed(
                include_bytes!("../assets/fonts/NotoSansSC-Regular.otf").as_slice(),
            )])
            .expect("load bundled CJK font");
        theme::install(cx);
        actions::bind_keys(cx);

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(size(px(1280.), px(800.)), cx)),
            window_min_size: Some(size(px(880.), px(600.))),
            app_id: Some("com.moji.notes".into()),
            ..TitleBar::window_options()
        };
        gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| app::AppRoot::new(window, cx))
        })
        .expect("open notes window");
        cx.activate(true);
    });
}
```

### 10.2 Actions 与键绑定

```rust
actions!(moji, [NewNote, SaveNow, FocusSearch, TogglePreview, ToggleTheme,
                RefreshNotes, ImportMarkdown, ExportMarkdown, OpenApiDialog, DeleteNote]);

pub fn bind_keys(cx: &mut App) {
    let mac = cx.platform_info().is_mac();
    cx.bind_keys([
        KeyBinding::new(if mac { "cmd-n" } else { "ctrl-n" }, NewNote, None),
        KeyBinding::new(if mac { "cmd-s" } else { "ctrl-s" }, SaveNow, None),
        KeyBinding::new(if mac { "cmd-f" } else { "ctrl-f" }, FocusSearch, None),
        KeyBinding::new(if mac { "cmd-e" } else { "ctrl-e" }, TogglePreview, None),
    ]);
}
```

### 10.3 自动保存状态机

```rust
// AutoSave 只存修订号/定时器/状态；current 与 repo 在 NotesStore 上。
pub struct AutoSave { dirty_rev: u64, saved_rev: u64, debounce: Option<Task<()>>,
                      in_flight: bool, state: SaveState }
impl NotesStore {
    pub fn mark_dirty(&mut self, cx: &mut Context<Self>) {
        self.autosave.dirty_rev += 1;
        self.autosave.state = SaveState::Unsaved;
        self.autosave.debounce.take();               // drop = 取消旧防抖
        self.autosave.debounce = Some(cx.spawn(|this, cx| async move {
            smol::Timer::after(Duration::from_millis(700)).await;
            this.update(cx, |store, cx| store.persist(cx)).ok();
        }));
    }
    pub fn persist(&mut self, cx: &mut Context<Self>) {
        let a = &mut self.autosave;
        if a.in_flight || a.saved_rev == a.dirty_rev { return; }
        let Some(current) = self.current.clone() else { return; };
        let revision = a.dirty_rev;
        a.in_flight = true;
        a.state = SaveState::Saving;
        cx.spawn(move |this, cx| async move {
            let result = this.update(cx, |store, _| {
                store.repo.update(&current.id, NoteInput::from(&current)) // 应用内辅助转换
            });
            this.update(cx, |store, cx| {
                store.autosave.in_flight = false;
                match result {
                    Ok(Ok(note)) => {
                        store.autosave.saved_rev = revision;
                        if store.autosave.dirty_rev == revision {
                            store.current = Some(note.clone());
                            store.replace_in_list(note);          // 应用内辅助
                            store.autosave.state = SaveState::Saved;
                        } else {
                            store.autosave.state = SaveState::Unsaved;
                            store.schedule_retry(cx);             // 应用内辅助：300ms 后 persist
                        }
                    }
                    _ => store.autosave.state = SaveState::Failed,
                }
                cx.notify();
            }).ok();
        });
    }
}
```

### 10.4 根视图骨架

```rust
impl Render for NotesApp {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex().size_full().bg(cx.theme().background)
            .child(self.render_title_bar(cx))
            .child(h_flex().flex_1().min_h_0()
                .child(views::sidebar::render(self, cx))
                .child(v_flex().flex_1().min_w_0()
                    .child(views::toolbar::render(self, cx))
                    .when_some(self.store.read(cx).error.clone(), |this, msg| {
                        this.child(Alert::error("err", msg).banner())
                    })
                    .child(self.render_body(cx))
                    .child(views::status_bar::render(self, cx))))
    }
}
```

### 10.5 侧栏

```rust
pub fn render(app: &mut NotesApp, cx: &mut Context<NotesApp>) -> impl IntoElement {
    v_flex().w(px(280.)).h_full().bg(cx.theme().sidebar)
        .border_r_1().border_color(cx.theme().sidebar_border)
        .child(h_flex().h(px(76.)).px(px(22.)).gap_3()
            .child(div().size(px(39.)).rounded(px(11.)).bg(cx.theme().primary))
            .child(div().text_xl().child("墨记"))
            .child(div().text_xs().child("MOJI NOTES")))
        .child(v_flex().px(px(16.)).gap_3()
            .child(Button::new("new").primary().label("新建笔记").icon(IconName::Plus)
                .w_full().on_click(cx.listener(|this, _, _, cx| this.create_note(cx))))
            .child(Input::new(&app.search_input)
                .prefix(Icon::new(IconName::Search)).cleanable(true)))
        .child(List::new(&app.note_list).flex_1())
        .child(h_flex().p(px(14.)).gap_2()
            .child(Button::new("api").ghost().label("Agent API")
                .on_click(cx.listener(|this, _, window, cx| this.open_api(window, cx))))
            .child(Tag::secondary().child("SQLite")))
}
```

### 10.6 笔记列表委托

```rust
impl ListDelegate for NoteListDelegate {
    type Item = ListItem;
    fn items_count(&self, _: usize, _: &App) -> usize { self.notes.len() }
    fn render_item(&mut self, ix: IndexPath, _: &mut Window, cx: &mut Context<ListState<Self>>)
        -> Option<Self::Item> {
        let note = self.notes.get(ix.row)?;
        let id = note.id.clone();
        let on_select = self.on_select.clone();
        Some(ListItem::new(id.clone())
            .selected(self.selected.as_deref() == Some(id.as_str()))
            .on_click(move |_, window, cx| on_select(id.clone(), window, cx))
            .child(v_flex().gap_1().min_w_0()
                .child(h_flex().gap_1()
                    .when(note.pinned, |t| t.child(Icon::new(IconName::Pin).xsmall()))
                    .child(div().truncate().child(note.display_title())))
                .child(div().text_xs().text_color(cx.theme().muted_foreground)
                    .child(plain_text_excerpt(&note.content, 88)))))
    }
    fn set_selected_index(&mut self, ix: Option<IndexPath>, _: &mut Window, cx: &mut Context<ListState<Self>>) {
        self.selected = ix.and_then(|i| self.notes.get(i.row).map(|n| n.id.clone()));
        cx.notify();
    }
}
```

### 10.7 编辑器与预览

```rust
let editor = cx.new(|cx| TextareaState::new(window, cx)
    .placeholder("从一个想法开始，用 Markdown 书写…").default_value(content).soft_wrap(true));
let sub = cx.subscribe(&editor, |this, state, _: &InputEvent, cx| {
    let text = state.read(cx).value();
    this.store.update(cx, |s, cx| s.on_content_change(text, cx));
    cx.notify();
});
let preview = cx.new(|cx| TextViewState::markdown("", cx));
preview.update(cx, |state, cx| state.set_text(&note.content, cx));
TextView::new(&preview).selectable(true)
    .style(markdown_style(cx)).on_link_click(|url, _, cx| open_checked_url(url, cx))
```

### 10.8 删除确认与 API 弹窗

```rust
fn ask_delete(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
    let store = self.store.clone();
    window.open_alert_dialog(cx, move |alert, _, _| {
        alert.title("删除这篇笔记？").description("将被永久删除，此操作无法撤销。")
            .ok_text("确认删除").ok_variant(ButtonVariant::Danger).show_cancel(true)
            .on_ok({ let store = store.clone();
                move |_, window, cx| { store.update(cx, |s, cx| s.delete(&id, window, cx)); true } })
    });
}
let token_input = cx.new(|cx| InputState::new(window, cx).masked(true));
window.open_dialog(cx, move |dialog, _, _| {
    dialog.title("让 Agent 读写你的笔记")
        .child(v_flex().gap_3()
            .child(div().font_family("monospace").child(self.api_base.clone()))
            .child(Input::new(&token_input).mask_toggle().content_type(InputContentType::Password))
            .child(Clipboard::new("copy-curl").value(self.curl.clone()).label("复制 curl")))
        // Dialog::footer 收的是 impl IntoElement（dialog.rs:424），不是渲染闭包；
        // 用 DialogFooter 组合按钮（footer.rs:6），DialogClose 会自动关闭对话框。
        .footer(
            DialogFooter::new().gap_2()
                .child(DialogClose::new().child(Button::new("close").label("关闭")))
                .child(DialogAction::new().child(
                    Button::new("save").primary().label("保存并验证"),
                )),
        )
});
```

## 11. 待决问题

| # | 问题 | 影响 | 建议 |
| --- | --- | --- | --- |
| Q1 | 正式版是否必须保留 Agent REST？ | B vs B+ | 保留（B+） |
| Q2 | 是否与 Web 共享实例？单换行 `<br>` 是否一致？ | A+ 回退 / breaks 差异 | 不共享；按 GFM 标准并标注差异 |
| Q3 | 暗色主题与导入/导出是否首版必须？ | 主题/文件 I/O 工作量 | 都要：暗色 Phase 5、导入导出 Phase 4（GPUI 对话框，无需 rfd） |
| Q4 | 内置 CJK 字体子集？1MB 上限？多窗口？ | 体积/校验/架构 | 内置；保留 1MB；首版单窗口对齐 Web |
