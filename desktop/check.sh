#!/usr/bin/env bash
# 墨记桌面骨架：一键编译检查（headless 环境验收命令，无需显示器）。
#
# 用法：
#   ./check.sh            # cargo check
#   ./check.sh --release  # 额外参数原样透传给 cargo check
set -euo pipefail
cd "$(dirname "$0")"
ROOT="$(cd .. && pwd)"

export CARGO_HOME="${CARGO_HOME:-$ROOT/.cache/cargo-home}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/.cache/gpui-target}"
export CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}"

offline=()
if [ -d "$CARGO_HOME/registry" ]; then
  offline=(--offline)
fi

exec cargo check --locked "${offline[@]}" "$@"