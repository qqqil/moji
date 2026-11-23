# BUILD-LOG — desktop（墨记 GPUI 桌面骨架）

记录本机（headless Linux、22 核 / 内存紧张）上从零搭建 `notes/desktop` 的真实命令与结果。
所有 cargo 命令都使用仓库内共享的 cargo home / target 目录（默认 `~/.cargo` 只读）：

```bash
export CARGO_HOME=/home/andy/work/github/notes/.cache/cargo-home
export CARGO_TARGET_DIR=/home/andy/work/github/notes/.cache/gpui-target
export CARGO_INCREMENTAL=0
cd /home/andy/work/github/notes/desktop
```

## 1. 依赖方式确认

- `gpui-kit` 以路径依赖引入，未改动 gpui-kit 仓库：
  `gpui-kit = { path = "/home/andy/work/github/gpui-kit/crates/kit" }`
- 版本/feature 假设取自 `/home/andy/work/github/gpui-kit/Cargo.toml`：
  `gpui-kit 0.9.1`、默认 features（`component` + `assets`），GPUI 快照 `=0.3.12`。
- `Cargo.toml` 加了空 `[workspace]`，让本 crate 成为独立 workspace（不继承 gpui-kit 的 workspace 配置）。

## 2. 首次依赖解析（失败并修正）

| 命令 | 结果 |
| --- | --- |
| `nice -n 5 cargo check --offline -j 8`（无 `--locked`，首次生成 lock） | ❌ `failed to select a version for async-executor = "^1.5.0"`: 本地索引中 1.14.0 被 yank，离线解析失败 |
| `nice -n 5 cargo check -j 8`（去掉 `--offline`，走 USTC 镜像） | ✅ 解析成功，生成 `Cargo.lock`（解析到 `async-executor 1.14.1`），随后编译依赖；约 4m01s 完成 hello-world 阶段检查 |

说明：gpui-kit 自带的 `Cargo.lock` 锁的是 `async-executor 1.14.0`（已被 yank），
本项目独立解析到 `1.14.1`，因此依赖缓存需要重新编译一次；之后即可用 `--locked --offline` 复用缓存。

## 3. 主体代码编译（增量）

| 命令 | 结果 |
| --- | --- |
| `cargo check --locked --offline -j 8`（首次全量 app.rs/model.rs/main.rs） | ❌ 1 个错误：`E0433 cannot find type StatusBar in this scope`（`StatusBar` 不在 `component::*` 根导出，需 `component::status_bar::StatusBar`） |
| 修正 import 后再检查 | ✅ `Finished dev profile in 1.15s`，仅 1 个 warning：`SaveStatus::label` 未使用 |
| 使用 `label()` 后最终检查 | ✅ **exit 0，零 warning，零 error**：`Finished dev profile in 1.45s` |

最终验收命令（可复现）：

```bash
cd /home/andy/work/github/notes/desktop
CARGO_HOME=/home/andy/work/github/notes/.cache/cargo-home \
CARGO_TARGET_DIR=/home/andy/work/github/notes/.cache/gpui-target \
CARGO_INCREMENTAL=0 nice -n 5 cargo check --locked --offline -j 8
# → Finished `dev` profile [unoptimized] target(s) in ~1.5s (增量) / exit 0 / 0 warnings
```

## 4. cargo build（可选，已执行）

| 命令 | 结果 |
| --- | --- |
| `nice -n 5 cargo build --locked --offline -j 8` | ✅ **exit 0，2m01s**，产出可执行文件 |
| 产物 | `/home/andy/work/github/notes/.cache/gpui-target/debug/notes-desktop`（137 MB，ELF 64-bit x86-64，dynamic） |
| 动态库自检 | `ldd .../notes-desktop \| grep "not found"` → 无缺失（0 条） |

> 未启动 GUI（headless 环境，按任务约束不打开窗口）。GUI 实际渲染需要在有 X11/Wayland 的桌面会话中执行：
> `cargo run --locked --offline`（窗口标题「墨记 — 桌面笔记」，1180×780）。

## 5. 代码规模

```
src/main.rs     55 行   入口 / 窗口 / actions! / KeyBinding
src/app.rs     718 行   NotesApp：侧栏、工具栏、编辑器、Markdown 预览、状态栏、自动保存、对话框
src/model.rs   279 行   Note / NotesRepo / InMemoryRepo / 3 条示例笔记 / REST 后端注释模板
README.md      122 行   运行方式、功能、Web↔桌面映射、真实 REST 契约与后续步骤
```

## 6. 已知问题与取舍

- 首轮 `--offline` 解析失败属于索引 yank 导致的解析问题，非代码问题；按任务说明去掉 `--offline` 一次后恢复正常。
- `StatusBar` 需要从 `gpui_kit::component::status_bar` 显式导入（根 glob 未导出），其余组件均可从 `component::*` 获取。
- `cargo build` 曾与 Lead 的共享 target 目录并行使用；均使用 `-j 8` 且 `nice -n 5`，未出现 OOM/锁冲突。
- 当时所有数据只在内存中，进程退出即丢失；现已支持将命令行或文件管理器打开的 Markdown 文件写回原文件。
## 7. Lead 独立复核（2026-11-13）

| 项目 | 命令 | 结果 |
| --- | --- | --- |
| 编译 | `cargo check --locked --offline -j 8` | ✅ exit 0，0 error / 0 warning（1.19s 增量） |
| 链接 | `cargo build --locked --offline -j 8` | ✅ exit 0，`debug/notes-desktop` 143,551,776 B ELF，`ldd` 无缺失 |
| 真实开窗 | `env -u WAYLAND_DISPLAY DISPLAY=:0 ./notes-desktop` | ✅ 窗口出现：`wmctrl -l` → `墨记 — 桌面笔记`（0x01600001），进程存活 10s+ |
| 帧捕获 | `scrot -w <WID>` | ⚠️ 黑屏：本 VM 无 `/dev/dri`、Vulkan 无设备（MESA: failed to create dri2 screen），属渲染后端限制，非应用错误 |
| 文稿校正 | model.rs / README.md | REST 契约已对齐真实 Web（PATCH、String UUID、`{note}`/`{notes,total}` 信封、Bearer），占位文案统一为「未命名笔记」 |

> 结论：编译/链接/开窗三项均为实测通过；截图受限于无 GPU 的虚拟化环境，渲染效果需在真实桌面会话确认。
