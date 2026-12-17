#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"
CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/.cache/cpui-target}"

"$SCRIPT_DIR/build.sh" --release

install -Dm755 "$CARGO_TARGET_DIR/release/notes-desktop" "$PREFIX/bin/notes-desktop"
install -Dm644 "$SCRIPT_DIR/assets/moji.svg" \
  "$PREFIX/share/icons/hicolor/scalable/apps/moji.svg"
install -Dm644 "$SCRIPT_DIR/assets/mermaid.LICENSE" \
  "$PREFIX/share/licenses/moji/mermaid.LICENSE"
install -Dm644 "$SCRIPT_DIR/assets/mathjax.LICENSE" \
  "$PREFIX/share/licenses/moji/mathjax.LICENSE"

mkdir -p "$PREFIX/share/applications"
DESKTOP_FILE="$PREFIX/share/applications/moji.desktop"
printf '%s\n' \
  '[Desktop Entry]' \
  'Type=Application' \
  'Name=墨记' \
  'GenericName=Markdown 笔记' \
  'Comment=打开并编辑 Markdown 文件' \
  "Exec=$PREFIX/bin/notes-desktop %f" \
  'Icon=moji' \
  'Terminal=false' \
  'StartupNotify=true' \
  'Categories=Utility;TextEditor;' \
  'Keywords=Markdown;笔记;Notes;' \
  'MimeType=text/markdown;text/x-markdown;' \
  > "$DESKTOP_FILE"

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$PREFIX/share/applications"
fi
if command -v gio >/dev/null 2>&1; then
  gio mime text/markdown moji.desktop >/dev/null
  gio mime text/x-markdown moji.desktop >/dev/null
elif command -v xdg-mime >/dev/null 2>&1; then
  xdg-mime default moji.desktop text/markdown
  xdg-mime default moji.desktop text/x-markdown
fi

printf '安装完成：%s\n' "$PREFIX/bin/notes-desktop"
printf '桌面入口：%s\n' "$DESKTOP_FILE"
printf '默认关联：text/markdown、text/x-markdown\n'
