# 墨记 · 桌面版（CPUI）

「墨记」桌面笔记应用使用 Rust 和 [CPUI](https://cpui.io) 构建。窗口、文本、图片和控件全部由 CPU 原生渲染，不依赖浏览器或 GPU；Mermaid 和 LaTeX 仅复用仓库原有的本机 Chrome/MathJax 渲染资产。

普通笔记当前保存在进程内存中（`InMemoryRepo`），通过文件管理器或命令行打开的 Markdown 文件会写回原文件。界面不依赖 Web 前端或 Express 服务，单实例接管只使用本机回环地址。

## 代码结构

- `src/main.rs`：进程入口、单实例启动、action 定义
- `src/app.rs`：共享应用、独立文档窗口、侧栏、编辑器、自动保存和文件操作
- `src/windows.rs`：窗口选项、快捷键和已有实例消息
- `src/markdown.rs`：Markdown AST、原生预览、代码高亮和异步渲染缓存
- `src/clipboard.rs`：图片解码、图片剪贴板和本地图片保存
- `src/latex.rs`：MathJax 调用、SVG 栅格化
- `src/mermaid.rs`：Mermaid 后台渲染和 PNG 解码
- `src/model.rs`：`Note`、`NotesRepo`、`InMemoryRepo` 和 REST 契约说明
- `src/directory.rs` / `session.rs` / `instance.rs`：目录扫描、会话恢复和单实例协议

## 构建与运行

```bash
cd desktop
./build.sh            # debug 编译
./build.sh --release  # release 编译
./build.sh --run      # 编译后运行（需要真实桌面会话）
./check.sh            # 编译检查，无需显示器
./run.sh              # 运行已有构建配置
./install.sh          # release 编译、用户级安装并关联 Markdown 文件
./run.sh -- README.md # 打开并编辑指定文件；文件参数位于 -- 之后
```

脚本将 `CARGO_HOME` 默认设为 `notes/.cache/cargo-home`，将 `CARGO_TARGET_DIR` 默认设为 `notes/.cache/cpui-target`。已有环境变量优先。`build.sh` 会在离线构建失败后联网解析一次；之后使用 `Cargo.lock`。

手动等价命令：

```bash
export CARGO_HOME=/home/andy/work/github/notes/.cache/cargo-home
export CARGO_TARGET_DIR=/home/andy/work/github/notes/.cache/cpui-target
export CARGO_INCREMENTAL=0
cd /home/andy/work/github/notes/desktop
cargo check --locked -j 8
cargo build --locked -j 8
cargo run --locked
```

CPUI 通过本地路径依赖引入：

```toml
cpui = { path = "/home/andy/work/github/cpui/crates/cpui", features = ["jpeg", "webp"] }
```

Markdown 使用 `pulldown-cmark`，代码高亮使用 `syntect`，SVG 使用 `resvg` 转为 CPUI 位图，常见图片格式统一由 `image` 解码。

## 功能

| 功能 | 当前行为 |
| --- | --- |
| 笔记列表 | 内置 3 条中文示例笔记；置顶在前，显示标题和相对更新时间 |
| 搜索 | 按标题、正文、最近路径和目录文件名实时过滤 |
| 编辑 | 新建、选择、重命名、正文编辑、置顶、删除确认；编辑器支持撤销、重做、选择和 IME |
| 阅读 / 编辑预览 | 默认阅读模式；编辑模式左侧写 Markdown、右侧实时预览，两个区域均可拖动调宽 |
| Markdown | 标题、段落、粗体、斜体、删除线、行内代码、链接、引用、有序/无序/任务列表、表格、代码高亮和分隔线 |
| 文件与目录树 | 文件菜单或快捷键打开文件/目录；后台扫描、目录树展开、文件过滤、当前文件高亮、刷新和关闭 |
| 最近打开 | 最多 10 个文件或目录；启动时恢复上次文件和目录；可关闭并从最近列表移除 |
| 窗口行为 | 点击不同文件在当前窗口重新读取并渲染，切换前保存待写入修改；支持拖放 Markdown 文件 |
| 自动保存 | 编辑后 700ms 防抖保存；`Ctrl/Cmd+S` 立即保存；后台单线程顺序写入，关闭窗口时同步落盘 |
| 图片 | 本地相对/绝对图片、data URL、PNG/JPEG/WebP/GIF/BMP/ICO/TIFF/PNM 和 SVG；剪贴板图片保存到文档旁 `assets` |
| 图片复制 | 编辑器中选中完整的图片 Markdown 后复制，可将图片本身写入系统剪贴板 |
| LaTeX | 行内 `$…$` 和独立 `$$…$$`；MathJax 生成 SVG 后以 2 倍位图显示，支持主题前景色 |
| Mermaid | 代码块通过本机 Chrome/Chromium 后台渲染为 PNG 并缓存，支持浅色/深色主题 |
| 主题 | 浅色、深色和首次启动时跟随系统；所有窗口共享外观 |
| 窗口布局 | 默认 1180×780，最小 900×600；侧栏与编辑/预览分栏均可拖动 |

快捷键使用 CPUI `Keymap`，`mod` 在非 Apple 平台为 Ctrl、Apple 平台为 Cmd：

| 快捷键 | Action | 功能 |
| --- | --- | --- |
| `Ctrl/Cmd + Shift + O` | `OpenFile` | 打开 Markdown 文件 |
| `Ctrl/Cmd + O` | `OpenDirectory` | 打开目录 |
| `Ctrl/Cmd + R` | `Refresh` | 保存并刷新当前文档和目录 |
| `Ctrl/Cmd + N` | `NewNote` | 新建笔记 |
| `Ctrl/Cmd + F` | `FocusSearch` | 聚焦搜索框 |
| `Ctrl/Cmd + S` | `SaveNow` | 立即保存 |
| `Ctrl/Cmd + E` | `TogglePreview` | 切换阅读 / 编辑预览 |

## 数据层与真实后端

`src/model.rs` 中的 `NotesRepo` 隔离了 UI 和存储实现。当前 `InMemoryRepo` 用于演示，退出进程后普通笔记丢失；外部 Markdown 文件不受影响。

真实 Web 契约记录在 `model.rs` 末尾：

- `GET /api/notes` → `{ notes, total }`
- `POST /api/notes` → `201 { note }`
- `GET /api/notes/:id` → `{ note }`
- `PATCH /api/notes/:id` → `{ note }`
- `DELETE /api/notes/:id` → `204`
- `Note.id` 是 UUID 字符串，`updatedAt` 是 ISO-8601 UTC 字符串，鉴权使用 `Authorization: Bearer $NOTES_API_TOKEN`

接入 REST 时需要同步调整当前骨架的 `u64` ID、秒级时间戳和响应信封。后台请求可在线程中执行，再通过通道和 CPUI `Waker` 更新 UI。

## 已知限制

1. 普通笔记尚未接入 REST 或 SQLite，重启后丢失。
2. 外部文件仅支持 UTF-8 文本；保存失败会在侧栏显示错误。
3. 在线 `http(s)` 图片不会下载；本地图片和 data URL 可显示。
4. LaTeX 使用 MathJax 常见语法，不等同于完整 TeX Live；公式以位图块显示，复杂行内公式不参与浏览器式文字流基线排版。
5. Mermaid 是静态 PNG，不支持图内链接、缩放和拖动；渲染依赖本机 Chrome/Chromium，可用 `MOJI_CHROME` 指定路径。
6. 剪贴板图片可直接粘贴；文件管理器复制的“图片文件路径”暂不作为图片粘贴。
7. 目录最多扫描 5000 项，跳过隐藏目录和符号链接目录；非 Markdown 文件仅展示。
8. 文件菜单是 CPUI 窗口内菜单，不是 macOS 系统菜单；暂无托盘和全局快捷键。
9. 当前虚拟机中的 `scrot` 对墨记和 CPUI 官方 `hello` 都捕获为黑帧，即使 CPUI 日志确认首帧已绘制；真实视觉效果仍需在目标桌面环境复核。

构建和实测记录见 [`BUILD-LOG.md`](./BUILD-LOG.md)。
