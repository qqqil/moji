#!/usr/bin/env bash
# 构建 Linux 发布包（GitHub Releases 资产，供 AUR moji-bin 使用）。
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
DIST="${DIST:-$ROOT/dist}"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$SCRIPT_DIR/Cargo.toml" | head -n1)"
if [ -z "$VERSION" ]; then
  echo "错误：无法从 desktop/Cargo.toml 读取版本号" >&2
  exit 1
fi

"$SCRIPT_DIR/build.sh" --release

BIN="${CARGO_TARGET_DIR:-$ROOT/.cache/cpui-target}/release/notes-desktop"
if [ ! -x "$BIN" ]; then
  echo "错误：未找到 release 二进制 $BIN" >&2
  exit 1
fi

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
NAME="moji-$VERSION-x86_64"
mkdir -p "$STAGE/$NAME/licenses"
install -m755 "$BIN" "$STAGE/$NAME/notes-desktop"
install -m644 "$SCRIPT_DIR/assets/moji.svg" "$STAGE/$NAME/moji.svg"
install -m644 "$SCRIPT_DIR/assets/mermaid.LICENSE" "$STAGE/$NAME/licenses/mermaid.LICENSE"
install -m644 "$SCRIPT_DIR/assets/mathjax.LICENSE" "$STAGE/$NAME/licenses/mathjax.LICENSE"
cat > "$STAGE/$NAME/moji.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=墨记
GenericName=Markdown 笔记
Comment=打开并编辑 Markdown 文件
Exec=notes-desktop %f
Icon=moji
Terminal=false
StartupNotify=true
Categories=Utility;TextEditor;
Keywords=Markdown;笔记;Notes;
MimeType=text/markdown;text/x-markdown;
EOF

mkdir -p "$DIST"
TARBALL="$DIST/$NAME.tar.gz"
tar -C "$STAGE" -czf "$TARBALL" "$NAME"
SHA="$(sha256sum "$TARBALL" | awk '{print $1}')"

printf '发布包：%s\n' "$TARBALL"
printf '版本：%s\n' "$VERSION"
printf 'SHA256：%s\n' "$SHA"
printf '\n上传到 GitHub Release v%s 后，把 SHA256 填入 packaging/aur/PKGBUILD 的 sha256sums_x86_64。\n' "$VERSION"
