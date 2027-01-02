#!/usr/bin/env bash
# 构建 so-env（湖阳环保非标箱槽与水处理装备插件）
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WS="$(cd "$ROOT/.." && pwd)"
CLI="${SOLIDCRAFT_CLI:-/Applications/SolidCraft.app/Contents/MacOS/solidcraft-cli}"
STAGE="$(mktemp -d)/so-env"
trap 'rm -rf "$(dirname "$STAGE")"' EXIT

export PATH="$HOME/.cargo/bin:$PATH"

echo "=== 1/5 编译原生单测与 Clippy 门禁"
(cd "$WS" && cargo test -p pv-standards -p env-schema --quiet)
(cd "$WS" && cargo clippy -p pv-standards -p env-schema -p so-env-wasm --all-targets -- -D warnings)

echo "=== 2/5 编译 so-env-wasm (wasm32-unknown-unknown --release)"
(cd "$WS/so-env-wasm" && cargo build --target wasm32-unknown-unknown --release)

echo "=== 3/5 组件化"
cp "$ROOT/manifest/plugin.json" "$ROOT/plugin.json"
python3 "$ROOT/tests/manifest_rust_sync.py"
wasm-tools component new \
  "$WS/../.build/so-pv/wasm32-unknown-unknown/release/so_env_wasm.wasm" \
  -o "$ROOT/plugin.wasm"

echo "=== 4/5 暂存校验与插件测试"
mkdir -p "$STAGE"
cp "$ROOT/plugin.json" "$ROOT/plugin.wasm" "$STAGE/"
cp -R "$ROOT/layouts" "$ROOT/tests" "$STAGE/"
"$CLI" plugin check "$STAGE"
"$CLI" plugin test "$STAGE" --require-cases

echo "=== 5/5 打包 dist/so-env-<version>.zip（不含 tests/ 与缓存）"
mkdir -p "$ROOT/dist"
python3 - "$ROOT" "$STAGE" <<'PY'
import json, pathlib, sys, zipfile
root = pathlib.Path(sys.argv[1])
stage = pathlib.Path(sys.argv[2])
manifest = json.loads((stage / "plugin.json").read_text(encoding="utf-8"))
version = manifest["version"]
out = root / "dist" / f"so-env-{version}.zip"
files = [stage / "plugin.json", stage / "plugin.wasm"]
layouts = stage / "layouts"
if layouts.exists():
    files.extend(sorted(p for p in layouts.rglob("*") if p.is_file() and p.name != ".DS_Store"))
with zipfile.ZipFile(out, "w", compression=zipfile.ZIP_DEFLATED) as z:
    for p in files:
        z.write(p, p.relative_to(stage).as_posix())
print(f"packaged: {out} ({out.stat().st_size} bytes, {len(files)} files, manifest={(stage/'plugin.json').stat().st_size} bytes)")
PY
