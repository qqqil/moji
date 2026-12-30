# 墨记 · 桌面版（CPUI）

「墨记」桌面笔记应用使用 Rust 和 [CPUI](https://cpui.io) 构建。窗口、文本、图片和控件全部由 CPU 原生渲染，不依赖浏览器或 GPU；Mermaid 和 LaTeX 使用内置脚本并由本机 Chrome/Chromium 辅助渲染。

普通笔记当前保存在进程内存中（`InMemoryRepo`），通过文件管理器或命令行打开的 Markdown 文件会写回原文件。单实例接管只使用本机回环地址。

## 代码结构

- `src/main.rs`：进程入口、单实例启动、action 定义
- `src/app.rs`：共享应用、独立文档窗口、侧栏、编辑器、自动保存和文件操作
- `src/windows.rs`：窗口选项、快捷键和已有实例消息
- `src/markdown.rs`：可复用的 `MarkdownView` Markdown 组件（AST 解析、排版样式、大文档虚拟列表、代码高亮缓存和异步资源渲染）
- `src/clipboard.rs`：图片解码、图片剪贴板和本地图片保存
- `src/latex.rs`：MathJax 调用、SVG 栅格化
- `src/mermaid.rs`：Mermaid 后台渲染和 PNG 解码
- `src/model.rs`：`Note`、`NotesRepo` 和 `InMemoryRepo`
- `src/directory.rs` / `session.rs` / `instance.rs`：目录读取、目录内搜索、会话恢复和单实例协议
- `src/update.rs`：读取 GitHub Releases 最新版本并与当前版本比较

## 构建与运行

```bash
cd desktop
./build.sh            # debug 编译
./build.sh --release  # release 编译
./build.sh --run      # 编译后运行（需要真实桌面会话）
./check.sh            # 编译检查，无需显示器
./run.sh              # 运行已有构建配置
./install.sh          # release 编译、用户级安装并关联 Markdown 文件
./package.sh          # 构建 GitHub Releases 发布包（dist/moji-<版本>-x86_64.tar.gz）
./run.sh -- README.md # 打开并编辑指定文件；文件参数位于 -- 之后
```

Windows（PowerShell）：

```powershell
cd desktop
.\build.ps1                  # debug 编译（保留控制台日志）
.\build.ps1 -Release         # release 编译（启动时不显示 cmd 控制台窗口）
.\build.ps1 -Release -Run    # 编译后直接运行
.\install.ps1                # release 编译、用户级安装并注册 Markdown 打开方式
```

Windows 默认把 `.ps1` 关联为记事本，直接双击会打开脚本而不是执行；双击请用 `install.cmd`（或 `build.cmd -Release`），它们会用 `-ExecutionPolicy Bypass` 调起对应的 PowerShell 脚本并在结束时暂停保留窗口，出错时也会暂停。在命令行中可设 `MOJI_NO_PAUSE=1` 跳过成功后的暂停。也可以右键 `install.ps1` 选择“使用 PowerShell 运行”。

`install.ps1` 默认安装到 `%LOCALAPPDATA%\Programs\Moji`，复制可执行文件和许可证，创建开始菜单快捷方式，并在 `HKCU\Software\Classes` 注册 `.md/.markdown/.mdown/.mkd` 的“打开方式”；可用 `-Prefix` 或 `MOJI_PREFIX` 修改安装目录。若 PowerShell 执行策略阻止脚本，可运行 `powershell -ExecutionPolicy Bypass -File .\install.ps1`。release 构建启用 `windows_subsystem = "windows"`，启动时不会弹出控制台窗口；debug 构建保留控制台便于查看日志。Windows 上会自动查找 Chrome/Edge/Chromium，也可用 `MOJI_CHROME` 指定路径。

Unix 脚本将 `CARGO_HOME` 默认设为 `notes/.cache/cargo-home`，将 `CARGO_TARGET_DIR` 默认设为 `notes/.cache/cpui-target`。已有环境变量优先。`build.sh` 会在离线构建失败后联网解析一次；之后使用 `Cargo.lock`。PowerShell 脚本沿用系统 Cargo 环境，`CARGO_TARGET_DIR` 设置后同样优先使用。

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

CPUI 通过本地相对路径依赖引入，需要将 CPUI 仓库检出在 `notes` 同级的 `cpui/` 目录（Linux 与 Windows 均保持该相对布局）：

```toml
cpui = { path = "../../cpui/crates/cpui", features = ["jpeg", "webp"] }
```

Markdown 渲染封装为独立组件 `markdown::MarkdownView`：通过 `MarkdownStyle` 配置页面留白、行高、标题字号、段落/列表/引用/代码/表格间距，以及大文档虚拟化阈值；外部编辑器只需调用 `parse()` 提交源码、`apply()` 接收异步事件、`show()` 绘制并返回 `MarkdownOutput`（链接点击、滚动区域与虚拟滚动锚点）。

Markdown 使用 `pulldown-cmark`，代码高亮使用 `syntect`，SVG 使用 `resvg` 转为 CPUI 位图，常见图片格式统一由 `image` 解码。代码块高亮结果按源码/语言/主题缓存，未变更源码不会重复解析；超过阈值的文档通过 CPUI 虚拟列表只构建可见块。

## 功能

| 功能 | 当前行为 |
| --- | --- |
| 笔记列表 | 内置 3 条中文示例笔记；置顶在前，显示标题和相对更新时间 |
| 搜索 | 按标题、正文、最近路径和目录文件名实时过滤 |
| 编辑 | 新建、选择、重命名、正文编辑、置顶、删除确认；编辑器支持撤销、重做、选择和 IME |
| 阅读 / 编辑预览 | 默认阅读模式；编辑模式左侧写 Markdown、右侧实时预览，两个区域均可拖动调宽 |
| Markdown | 独立 `MarkdownView` 组件：标题、段落、粗体、斜体、删除线、行内代码、链接、引用/GFM 提示块、有序/无序/任务列表、定义列表、表格、脚注、上下标、YAML front matter、代码高亮、公式、图片和分隔线；大文档按可见块虚拟渲染，代码高亮缓存 |
| 文件与目录树 | 文件菜单或快捷键打开文件/目录；展开目录时后台读取其内容，每秒重新读取已展开的目录以跟上磁盘变化；文件过滤（搜索整个目录）、当前文件高亮、刷新和关闭 |
| 最近打开 | 最多 10 个文件或目录；启动时恢复上次文件和目录；可关闭并从最近列表移除 |
| 窗口行为 | 点击不同文件在当前窗口重新读取并渲染，切换前保存待写入修改；支持拖放 Markdown 文件；切换回来或应用重启后恢复该文档上次的滚动位置 |
| 自动保存 | 编辑后 700ms 防抖保存；`Ctrl/Cmd+S` 立即保存；后台单线程顺序写入，关闭窗口时同步落盘 |
| 图片 | 本地相对/绝对图片、data URL、PNG/JPEG/WebP/GIF/BMP/ICO/TIFF/PNM 和 SVG；剪贴板图片保存到文档旁 `assets` |
| 图片复制 | 编辑器中选中完整的图片 Markdown 后复制，可将图片本身写入系统剪贴板 |
| LaTeX | 行内 `$…$` 和独立 `$$…$$`；MathJax 生成 SVG 后以 2 倍位图显示，支持主题前景色 |
| Mermaid | 代码块通过本机 Chrome/Chromium 后台渲染为 2 倍分辨率 PNG 并缓存，支持浅色/深色主题 |
| 主题 | 浅色、深色和首次启动时跟随系统；所有窗口共享外观 |
| 检查更新 | 启动后在后台请求 GitHub Releases 最新版本，侧栏底部显示当前版本与检查结果；有新版本时显示「新版本 vX.Y.Z」按钮打开发布页，也可从「帮助 → 检查更新」或侧栏按钮手动检查 |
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

## 发布（GitHub Releases + AUR）

应用内「检查更新」请求 `https://api.github.com/repos/qqqil/moji/releases/latest`，与当前 `desktop/Cargo.toml` 的 `version` 比较。发布仓库在 `src/update.rs` 的 `GITHUB_REPO` 中配置（默认 `qqqil/moji`，需与下方 GitHub 仓库和 AUR 源地址保持一致）。

每次发布新版本的步骤：

1. 修改 `desktop/Cargo.toml` 的 `version`（例如 `0.2.0`）。
2. 在 `desktop` 目录运行 `./package.sh`，生成 `dist/moji-<版本>-x86_64.tar.gz` 并打印 SHA256。
3. 在 GitHub 仓库 `qqqil/moji` 创建 Release，tag 为 `v<版本>`（如 `v0.2.0`），上传该 tar.gz；可用网页或 `gh release create v0.2.0 dist/moji-0.2.0-x86_64.tar.gz`。
4. 更新 `packaging/aur/PKGBUILD` 的 `pkgver` 与 `sha256sums_x86_64`，在 `packaging/aur` 运行 `makepkg --printsrcinfo > .SRCINFO`。
5. 把 `PKGBUILD` 与 `.SRCINFO` 推送到 AUR `moji-bin` 仓库。

首次发布到 AUR：

1. 在 <https://aur.archlinux.org> 注册账号，并在 Account 页面上传 SSH 公钥。
2. `git clone ssh://aur@aur.archlinux.org/moji-bin.git`（新包首次推送后由 AUR 自动创建），把 `packaging/aur/PKGBUILD` 与 `.SRCINFO` 放进去，提交并推送。
3. CachyOS 用户用 `paru -S moji-bin` 安装，之后随 `paru -Syu`（系统更新）升级；`moji-bin` 是预编译包，安装时从 GitHub Release 下载 tar.gz。

> AUR 是 Arch/CachyOS 用户安装第三方应用、获取升级的常规渠道；CachyOS 官方仓库（`cachyos` / `cachyos-extra-v3` 等）只由 CachyOS 团队维护，如需进入官方仓库须向 <https://github.com/CachyOS/PKGBUILDs> 提交 PR 并经维护者接受。应用内检查更新只做提示，正式升级仍由 pacman/paru 完成。

本地验证打包：把 `dist/moji-<版本>-x86_64.tar.gz` 复制到 `packaging/aur/` 后运行 `makepkg -f`，再用 `bsdtar -tf moji-bin-*.pkg.tar.zst` 检查包内容。

## 数据层

`src/model.rs` 中的 `NotesRepo` 隔离了 UI 和存储实现。当前 `InMemoryRepo` 用于演示，退出进程后普通笔记丢失；外部 Markdown 文件不受影响。后续接入本地持久化时实现 `NotesRepo` 即可替换，UI 层无需改动。

## 已知限制

1. 普通笔记尚未接入本地持久化，重启后丢失。
2. 外部文件仅支持 UTF-8 文本；保存失败会在侧栏显示错误。
3. 在线 `http(s)` 图片不会下载；本地图片和 data URL 可显示。
4. LaTeX 使用 MathJax 常见语法，不等同于完整 TeX Live；公式以位图块显示，复杂行内公式不参与浏览器式文字流基线排版。
5. Mermaid 是静态 PNG，不支持图内链接、缩放和拖动；渲染依赖本机 Chrome/Chromium，可用 `MOJI_CHROME` 指定路径。
6. 剪贴板图片可直接粘贴；文件管理器复制的“图片文件路径”暂不作为图片粘贴。
7. 目录树按需读取，单个目录最多显示前 10000 项；跳过隐藏目录和符号链接目录；非 Markdown 文件仅展示。搜索最多查看 50 万项、保留 5000 个匹配。
8. 文件菜单是 CPUI 窗口内菜单，不是 macOS 系统菜单；暂无托盘和全局快捷键。
9. 当前虚拟机中的 `scrot` 对墨记和 CPUI 官方 `hello` 都捕获为黑帧，即使 CPUI 日志确认首帧已绘制；真实视觉效果仍需在目标桌面环境复核。

构建和实测记录见 [`BUILD-LOG.md`](./BUILD-LOG.md)。
