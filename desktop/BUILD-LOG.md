# BUILD-LOG — desktop（墨记 CPUI 桌面版）

记录桌面端切换到 CPUI 后的真实构建和端到端验收。所有改动均在 `notes/desktop`，CPUI 仓库只作为路径依赖，没有修改其源码。

## 1. 框架与依赖

- CPUI：`/home/andy/work/github/cpui/crates/cpui`，启用 `jpeg`、`webp`
- Markdown：`pulldown-cmark 0.13.6`
- 代码高亮：`syntect 5.3.0`
- SVG 栅格化：`resvg 0.50.0`
- 图片解码：`image 0.25.10`
- 构建缓存默认目录：`notes/.cache/cpui-target`

旧 GPUI 依赖以及 `Entity`、`TextViewState`、`MarkdownPlugin` 等类型已从应用源码移除。文件、目录、会话和单实例协议继续复用。

## 2. 编译与链接

CPUI 自身检查：

```bash
cd /home/andy/work/github/cpui
cargo check -p cpui --all-features --locked
cargo test -p cpui --all-features --locked --test integration
```

结果：检查通过；集成测试 **459 passed，0 failed**。

桌面端：

```bash
cd /home/andy/work/github/notes/desktop
cargo check --locked -j 8
cargo build --locked -j 8
```

结果：

- `cargo check`：通过，0 error / 0 warning。
- `cargo build`：通过。
- 产物：`target/debug/notes-desktop`，65,198,456 字节（约 63 MB，debug）。
- `ldd`：无 `not found` 条目。

## 3. 真实窗口

启动命令：

```bash
env -u WAYLAND_DISPLAY DISPLAY=:0 \
  XDG_CONFIG_HOME=/home/andy/work/github/notes/.cache/cpui-smoke-config \
  XDG_DATA_HOME=/home/andy/work/github/notes/.cache/cpui-smoke-data \
  ./target/debug/notes-desktop ../.cache/cpui-smoke.md
```

结果：

- 进程稳定存活，未输出渲染或保存错误。
- `wmctrl -l` 出现 `cpui-smoke — 墨记`。
- 运行时 RSS 约 59 MB（仅为本机 debug 进程观测，不是跨框架基准）。
- 启动第二个不同文件，出现新窗口 `cpui-save — 墨记`。
- 再次启动同一路径，窗口数量不增加，已有窗口被复用。

### 关于黑帧

`scrot -w` 对墨记捕获为黑帧。使用同一桌面和命令捕获 CPUI 官方 `hello` 示例，结果同样为黑帧；`CPUI_TRACE=1` 同时记录：

```text
cpui: first frame started
cpui: frame drawn=true damaged=479874 repaint=false
cpui: first frame drawn
cpui: window shown
```

因此黑帧不是墨记特有绘制故障，而是当前 X11 捕获路径的限制。这里不把黑截图当作视觉验收通过，目标桌面的实际观感仍需复核。

## 4. Markdown、公式与 Mermaid

验收文档包含：

- 中文标题、粗体、斜体、链接和行内代码
- 任务列表和表格
- Rust 代码块及语法高亮
- 相对路径 SVG 图片
- 行内和独立 LaTeX 公式
- Mermaid 流程图

Markdown 在后台解析，图片、公式和 Mermaid 通过通道返回对应窗口。`/tmp/moji-latex-<pid>` 与 `/tmp/moji-mermaid-<pid>` 的最终临时文件均已生成并清理，未出现 Chrome、MathJax、Mermaid 或 SVG 栅格化错误。

## 5. 编辑与保存

通过 `xdotool` 在真实窗口执行：

1. 激活 `cpui-save` 窗口。
2. `Ctrl+E` 进入编辑预览。
3. 输入中文内容并按 `Ctrl+S`。
4. 继续输入，不按保存键，等待 1.5 秒。

读取原文件确认：

- `Ctrl+S` 后新增内容已写回。
- 后续输入在防抖后也已写回。
- 中文文本完整，文件仍位于原路径。
- 最终二进制中，输入后直接关闭窗口，最后内容也已写回，进程正常退出；关闭保存会等待此前写队列完成。

## 6. 标准脚本

`build.sh`、`check.sh`、`run.sh`、`install.sh` 的默认 target 已切换到 `.cache/cpui-target`。

最终使用脚本默认环境验收：

- `./build.sh`：首次离线因共享缓存缺少 `winit` 索引而按设计回退联网，随后编译成功，产物为 `.cache/cpui-target/debug/notes-desktop`。
- `./check.sh`：缓存补齐后离线检查通过，0 error / 0 warning。
- `cargo fmt --all --check`：通过。
- `bash -n build.sh check.sh run.sh install.sh`：通过。

## 7. 尚未覆盖

- Windows 和 macOS 实机行为。
- 目标桌面的人工视觉复核（当前捕获路径黑帧）。
- 文件管理器“复制图片文件”后粘贴；当前支持系统剪贴板中的图片本身。
- 普通笔记的 REST/SQLite 持久化；这是原有数据层待办，与 CPUI 无关。
