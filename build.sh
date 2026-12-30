#!/usr/bin/env bash
# 构建 so-pv：组装清单 → 编译 → 组件化 → 暂存校验 → 打包 dist。
# 不安装、不改动已安装插件（旧版 solidcraft 继续服务现有文件）。
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CRATE="$ROOT/wasm-plugin"
CLI="${SOLIDCRAFT_CLI:-/Applications/SolidCraft.app/Contents/MacOS/solidcraft-cli}"
STAGE="$(mktemp -d)/so-pv"
trap 'rm -rf "$(dirname "$STAGE")"' EXIT

export PATH="$HOME/.cargo/bin:$PATH"

echo "=== 1/5 组装并校验清单（manifest/ → plugin.json）"
python3 "$ROOT/scripts/manifest.py" build
python3 "$ROOT/tests/manifest_rust_sync.py"

echo "=== 2/5 编译（wasm32-unknown-unknown）"
(cd "$CRATE" && cargo build --target wasm32-unknown-unknown --release)

echo "=== 3/5 组件化"
wasm-tools component new \
  "$ROOT/../.build/so-pv/wasm32-unknown-unknown/release/so_pv_wasm.wasm" \
  -o "$ROOT/plugin.wasm"

echo "=== 4/5 暂存并校验（临时目录，插件文件夹名必须是 id）"
mkdir -p "$STAGE"
cp "$ROOT/plugin.json" "$STAGE/"
cp "$ROOT/plugin.wasm" "$STAGE/"
cp -R "$ROOT/layouts" "$ROOT/tests" "$ROOT/icons" "$ROOT/images" "$STAGE/"
python3 "$ROOT/scripts/manifest.py" check --manifest "$STAGE/plugin.json"
"$CLI" plugin check "$STAGE"
"$CLI" plugin test "$STAGE" --require-cases
python3 "$ROOT/tests/edit_transactions.py" "$CLI" "$STAGE"

echo "=== 5/5 打包 dist/so-pv-<version>.zip"
mkdir -p "$ROOT/dist"
python3 - "$ROOT" "$STAGE" <<'PY'
import json, pathlib, sys, zipfile
root = pathlib.Path(sys.argv[1])
stage = pathlib.Path(sys.argv[2])
manifest = json.loads((stage / "plugin.json").read_text(encoding="utf-8"))
version = manifest["version"]
out = root / "dist" / f"so-pv-{version}.zip"
files = [stage / "plugin.json", stage / "plugin.wasm"]
# 发布 zip 不打包 tests/（测试已在上一步暂存目录运行），并排除缓存/系统垃圾文件，避开宿主 256 条目上限
for d in ("layouts", "icons", "images"):
    base = stage / d
    if base.exists():
        files.extend(
            sorted(
                p
                for p in base.rglob("*")
                if p.is_file()
                and "__pycache__" not in p.parts
                and p.suffix != ".pyc"
                and p.name != ".DS_Store"
            )
        )
with zipfile.ZipFile(out, "w", compression=zipfile.ZIP_DEFLATED) as z:
    for p in files:
        z.write(p, p.relative_to(stage).as_posix())
print(f"packaged: {out} ({out.stat().st_size} bytes, {len(files)} files)")
PY
ls -lh "$ROOT/plugin.wasm" "$ROOT/dist/so-pv-"*.zip | tail -3