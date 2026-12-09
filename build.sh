#!/usr/bin/env bash
# 构建 so-pv：编译 → 组件化 → 暂存校验 → 回写 package。
# 不安装、不改动已安装插件（旧版 solidcraft 继续服务现有文件）。
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CRATE="$ROOT/wasm-plugin"
CLI="${SOLIDCRAFT_CLI:-/Applications/SolidCraft.app/Contents/MacOS/solidcraft-cli}"
STAGE="$(mktemp -d)/so-pv"
trap 'rm -rf "$(dirname "$STAGE")"' EXIT

export PATH="$HOME/.cargo/bin:$PATH"

echo "=== 1/4 编译（wasm32-unknown-unknown）"
(cd "$CRATE" && cargo build --target wasm32-unknown-unknown --release)

echo "=== 2/4 组件化"
wasm-tools component new \
  "$ROOT/../.build/so-pv/wasm32-unknown-unknown/release/so_pv_wasm.wasm" \
  -o "$ROOT/plugin.wasm"

echo "=== 3/4 暂存并校验（临时目录，插件文件夹名必须是 id）"
mkdir -p "$STAGE"
cp "$ROOT/plugin.json" "$STAGE/"
cp "$ROOT/plugin.wasm" "$STAGE/"
cp -R "$ROOT/layouts" "$ROOT/tests" "$ROOT/icons" "$ROOT/images" "$STAGE/"
# 清单在 SolidCraft 0.59.0+ 为 128 KiB 上限；无论源文件是缩进还是压缩格式，暂存时都压成紧凑 JSON。
python3 - "$STAGE/plugin.json" <<'PY'
import json, sys
p = sys.argv[1]
with open(p, encoding='utf-8') as f:
    manifest = json.load(f)
with open(p, 'w', encoding='utf-8') as f:
    json.dump(manifest, f, ensure_ascii=False, separators=(',', ':'))
PY
"$CLI" plugin check "$STAGE"
"$CLI" plugin test "$STAGE" --require-cases
python3 "$ROOT/tests/edit_transactions.py" "$CLI" "$STAGE"

echo "=== 4/4 完成"
ls -lh "$ROOT/plugin.wasm"
