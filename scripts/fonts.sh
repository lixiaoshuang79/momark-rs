#!/bin/bash
# 生成墨记主题内置字体（与 1.x `renderer/assets/fonts` 同一批字体，woff2 → ttf）。
#
# - Geist（无衬线）与 Newsreader（衬线）为 OFL 开源字体，转换结果入库（assets/fonts）。
# - Anthropic / AnthropicSerif 与 1.x 一样不入库（.gitignore），打包时从 1.x 源目录转换；
#   缺文件时字体栈自动落到 Geist / Newsreader，再到苹方 / 宋体。
# 需要 python3 + fontTools + brotli。
set -euo pipefail
cd "$(dirname "$0")/.."
SRC=${MOMARK_1X_FONTS:-../momark-electron/momark-app/packages/desktop/src/renderer/src/assets/fonts}
OUT=assets/fonts
mkdir -p "$OUT"
convert() { # $1 源 woff2  $2 目标 ttf
  python3 -I -c 'import sys
from fontTools.ttLib import TTFont
t = TTFont(sys.argv[1]); t.flavor = None; t.save(sys.argv[2])' "$1" "$2"
}
for pair in Anthropic:Anthropic AnthropicSerif:AnthropicSerif geist:Geist newsreader:Newsreader; do
  from=${pair%%:*}; to=${pair##*:}
  if [ -f "$SRC/$from.woff2" ]; then
    [ "$OUT/$to.ttf" -nt "$SRC/$from.woff2" ] || convert "$SRC/$from.woff2" "$OUT/$to.ttf"
  elif [ ! -f "$OUT/$to.ttf" ]; then
    echo "缺少 $SRC/$from.woff2，$to 不内置（字体栈会自动回退）" >&2
  fi
done
ls -la "$OUT"
