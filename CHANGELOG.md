# Changelog

本文件记录「墨记」的所有修改。每次改动都在此追加记录，最新内容放在最上面。

## 2026-12-18

### 变更

- 桌面端 CPUI 依赖从本地 `0.1.4` 更新至 `0.4.0`（`origin/dev` `b6acebc`），同步刷新 `desktop/Cargo.lock` 并重新编译安装。

### 新增

- 记忆每个文档的阅读滚动位置：在文件、最近打开或笔记之间切换（以及刷新当前文档、切换阅读/编辑预览布局）后，渲染会直接停留在上次浏览到的位置。
- 将外部文件的滚动位置和内置笔记的滚动位置写入会话文件（`session.json`），应用重启后打开上次文件、最近文件或内置笔记时同样恢复上次浏览位置。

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
