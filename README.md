# 墨记 · Markdown 笔记

「墨记」是一款使用 Rust 和 [CPUI](https://cpui.io) 构建的原生桌面 Markdown 笔记应用，窗口、文本、图片和控件全部由 CPU 原生渲染，不依赖浏览器或 GPU。

源码和详细说明见 [`desktop/`](desktop/README.md)。

## 快速开始

```bash
cd desktop
./build.sh --release
./run.sh -- README.md
```

安装到用户级目录并关联 Markdown 文件：

```bash
cd desktop
./install.sh
```

Windows：双击 `desktop\install.cmd`，或在 PowerShell 中运行：

```powershell
cd desktop
.\build.ps1 -Release
.\install.ps1
```
