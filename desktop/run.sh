#!/usr/bin/env bash
# 墨记桌面骨架：一键运行。
#
# 背景：本会话沙箱里 ~/.cargo 只读，构建依赖放在仓库内 .cache/。
# 本脚本自动设置 CARGO_HOME / CARGO_TARGET_DIR，避免手敲长路径出错。
# 若你自己的 ~/.cargo 可写、不想用共享缓存，先 export CARGO_HOME 再运行即可。
#
# 用法：
#   ./run.sh              # cargo run（需要真实桌面会话 X11/Wayland）
#   ./run.sh --release    # 额外参数原样透传给 cargo run
set -euo pipefail
cd "$(dirname "$0")"
ROOT="$(cd .. && pwd)"

export CARGO_HOME="${CARGO_HOME:-$ROOT/.cache/cargo-home}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/.cache/cpui-target}"
export CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}"

# 共享缓存存在才离线；否则去掉 --offline 联网解析一次（USTC 镜像）。
offline=()
if [ -d "$CARGO_HOME/registry" ]; then
  offline=(--offline)
fi

exec cargo run --locked "${offline[@]}" "$@"