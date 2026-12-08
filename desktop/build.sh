#!/usr/bin/env bash
# 墨记桌面骨架：一键编译。
#
# 自动设置 CARGO_HOME / CARGO_TARGET_DIR（本会话 ~/.cargo 只读，依赖在仓库内 .cache/），
# 自动处理「离线失败 -> 联网解析一次」的回退，编译完成后打印可执行文件路径。
#
# 用法：
#   ./build.sh             # debug 编译（默认）
#   ./build.sh --release   # release 编译
#   ./build.sh --run       # 编译后直接运行（需要真实桌面会话）
#   ./build.sh --release --run
#
# 你自己的 ~/.cargo 可写、不想用共享缓存时，先 export CARGO_HOME 再运行本脚本。
set -euo pipefail
cd "$(dirname "$0")"
ROOT="$(cd .. && pwd)"

export CARGO_HOME="${CARGO_HOME:-$ROOT/.cache/cargo-home}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/.cache/cpui-target}"
export CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}"

# 解析参数：--run 单独处理，其余透传给 cargo build。
RUN=0
CARGO_ARGS=()
for arg in "$@"; do
  if [ "$arg" = "--run" ]; then RUN=1; else CARGO_ARGS+=("$arg"); fi
done

# release 与否决定产物子目录。
PROFILE_DIR="debug"
for arg in ${CARGO_ARGS[@]+"${CARGO_ARGS[@]}"}; do
  [ "$arg" = "--release" ] && PROFILE_DIR="release"
done

command -v cargo >/dev/null 2>&1 || { echo "错误：未找到 cargo，请先安装 Rust 工具链。" >&2; exit 1; }

# 共享缓存存在才尝试离线；否则直接联网。
build() {
  local offline="$1"
  if [ "$offline" = "1" ]; then
    cargo build --locked --offline ${CARGO_ARGS[@]+"${CARGO_ARGS[@]}"}
  else
    cargo build --locked ${CARGO_ARGS[@]+"${CARGO_ARGS[@]}"}
  fi
}

echo "==> CARGO_HOME=$CARGO_HOME"
echo "==> CARGO_TARGET_DIR=$CARGO_TARGET_DIR"

if [ -d "$CARGO_HOME/registry" ]; then
  echo "==> 尝试离线编译…"
  if ! build 1; then
    echo "==> 离线失败（可能是依赖未缓存/被 yank），改用联网解析一次…" >&2
    build 0
  fi
else
  echo "==> 无共享缓存，联网解析并编译（首次较慢）…"
  build 0
fi

BIN="$CARGO_TARGET_DIR/$PROFILE_DIR/notes-desktop"
echo
echo "✅ 编译完成：$BIN"
if [ -f "$BIN" ]; then
  ls -lh "$BIN" | awk '{print "   大小:", $5}'
fi

if [ "$RUN" = "1" ]; then
  echo "==> 运行（需要真实桌面会话 X11/Wayland）…"
  exec "$BIN"
fi