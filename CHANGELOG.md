# Changelog

本文件记录「墨记」的所有修改。每次改动都在此追加记录，最新内容放在最上面。

## 2026-12-30

### 新增

- 新增应用内检查更新：启动后后台请求 GitHub Releases（`qqqil/moji`）最新版本并与当前版本比较，侧栏底部显示当前版本与检查结果；发现新版本时显示「新版本 vX.Y.Z」按钮打开发布页，「帮助 → 检查更新」或侧栏按钮可手动重新检查。
- 新增 Linux 发布包脚本 `desktop/package.sh`（生成 `dist/moji-<版本>-x86_64.tar.gz`）与 AUR `moji-bin` 打包文件 `packaging/aur/PKGBUILD`、`.SRCINFO`。

### 修复

- 修复目录树不随磁盘变化更新：已展开的目录每秒重新读取一次，新增、删除的文件和目录会自动出现或消失，不再需要手动刷新。
- 修复目录较大时靠后的条目不显示：原扫描上限为 5000 项，超出部分被截断；现在展开目录时才读取其内容，不再有总量上限（例如 `data/pf-opt-20261228` 这类排在 5000 项之后的目录）。

### 变更

- 目录树改为按需读取：只保存已展开目录的列表，折叠后再次展开时重新读取；单个目录最多显示前 10000 项，读取耗时较长时轮询间隔自动拉长。
- 目录搜索改为在后台搜索整个目录（最多查看 50 万项、保留 5000 个匹配），输入停顿 200ms 后开始，结果每 5 秒更新一次。

## 2026-12-21

### 修复

- 修复 Mermaid 图表在高分屏上显示模糊：Chrome 截图改为按 2 倍超采样（像素尺寸上限 4096），显示尺寸仍按图表原始逻辑尺寸布局，并清除 Mermaid 根 SVG 的 `max-width` 限制以免缩放被裁回。

## 2026-12-18

### 变更

- 桌面端 CPUI 依赖从本地 `0.1.4` 更新至 `0.4.0`（`origin/dev` `b6acebc`），同步刷新 `desktop/Cargo.lock` 并重新编译安装。

### 新增

- 新增 Windows PowerShell 构建/安装脚本 `desktop/build.ps1` 与 `desktop/install.ps1`：支持 release 编译、安装到 `%LOCALAPPDATA%\Programs\Moji`、创建开始菜单快捷方式并在 `HKCU\Software\Classes` 注册 Markdown 打开方式；同时提供 `desktop/install.cmd`、`desktop/build.cmd`，避免 Windows 默认把 `.ps1` 双击用记事本打开。
- 新增独立 `MarkdownView` 组件与 `MarkdownStyle` 排版配置：封装 Markdown 解析、异步资源、滚动锚点和 CPUI 渲染，统一页面留白、行高、标题层级与各块间距，优化引用/表格/代码块/提示块视觉样式。
- Markdown 语法扩展：支持脚注、定义列表、GFM 提示块（NOTE/TIP/IMPORTANT/WARNING/CAUTION）、上下标、智能标点和 YAML front matter。
- 大文档渲染优化：超过阈值时使用 CPUI 虚拟列表只渲染可见块，虚拟列表滚动位置改用顶部行锚点记忆；代码块高亮结果按语言/源码/主题缓存，未变更源码不会重复解析。
- 记忆每个文档的阅读滚动位置：在文件、最近打开或笔记之间切换（以及刷新当前文档、切换阅读/编辑预览布局）后，渲染会直接停留在上次浏览到的位置。
- 将外部文件的滚动位置和内置笔记的滚动位置写入会话文件（`session.json`），应用重启后打开上次文件、最近文件或内置笔记时同样恢复上次浏览位置。

### 修复

- 修复 Windows 双击 `install.cmd`/`build.cmd` 结束时出现“此时不应有 .”批处理解析错误：移除对 `%cmdcmdline%` 的探测，改为结束后直接暂停（命令行可设 `MOJI_NO_PAUSE=1` 跳过）。
- 修复 Windows 上已安装的 release 版启动时额外弹出 cmd 控制台窗口：入口启用 `windows_subsystem = "windows"`（debug 构建保留控制台），Chrome/Chromium 子进程启动使用 `CREATE_NO_WINDOW`，外部链接改用 `explorer.exe` 打开而不再经过 `cmd /C start`。
- 适配 Windows 平台：自动查找 Chrome/Edge/Chromium 安装路径，本地文件转换为合法的 `file:///` URL（含百分号转义和 `\\?\` 处理），并清理 `canonicalize` 在 Windows 返回的 `\\?\` 路径前缀；`desktop/Cargo.toml` 的 CPUI 依赖改为相对路径 `../../cpui/crates/cpui`，便于跨平台编译。
- 修复 Markdown 链接后紧跟中文标点时文字重叠：本地 CPUI `rich.rs` 合并绘制相邻富文本 run 时为每个 run 使用自身 x 坐标，而不是共用组起点坐标。

## 2026-12-17

### 变更

- 移除 Web 端，只保留 CPUI 桌面端：删除 React/Vite 前端（`src/`、`index.html`、`vite.config.ts`、`tsconfig.*.json`）、Express + SQLite 服务端（`server/`、`shared/`）、`package.json`、`package-lock.json`、`.env.example` 及本地构建产物。
- 应用图标从 `public/favicon.svg` 迁移到 `desktop/assets/moji.svg`，`desktop/install.sh` 同步更新。
- 重写根目录 `README.md`；清理 `desktop/README.md` 与 `desktop/src/model.rs` 中的 Web/REST 说明及占位代码。

### 修复

- 修复桌面端 Markdown 紧列表解析：列表项不再被拆成多个段落或吞掉后续文档，保留加粗、行内代码和任务列表。
- 修复有序列表忽略起始编号的问题。
- 修复表格忽略列对齐（`---:` 右对齐等）以及同一行单元格高度不一致的问题。
- 列表标记改为与首行文字顶部对齐。
- 渲染页中所有内容相关文本均可选中复制：工具栏文档标题、状态栏文件路径、列表编号/符号、代码块语言标签、公式源码、图片加载占位文本。
- 新增 3 个 Markdown 解析回归测试。
