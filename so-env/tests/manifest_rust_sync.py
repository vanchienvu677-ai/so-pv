#!/usr/bin/env python3
"""校验 so-env/manifest/plugin.json、so-env/plugin.json 与 Rust 入口分发的一致性。"""
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
WS = ROOT.parent
manifest_src = ROOT / "manifest" / "plugin.json"
manifest_out = ROOT / "plugin.json"

errors = []
if manifest_src.read_text(encoding="utf-8") != manifest_out.read_text(encoding="utf-8"):
    errors.append("so-env/manifest/plugin.json 与 so-env/plugin.json 不一致")

manifest = json.loads(manifest_out.read_text(encoding="utf-8"))
entries = manifest["runtime"]["entries"]
entry_names = {e["name"] for e in entries}

if len(entries) > 32:
    errors.append(f"入口数量超宿主上限 32: {len(entries)}")

size = manifest_out.stat().st_size
if size > 131072:
    errors.append(f"plugin.json 超 128 KiB 上限: {size} bytes")

lib_rs = (WS / "so-env-wasm" / "src" / "lib.rs").read_text(encoding="utf-8")
m_match = re.search(r"let out = match entry\.as_str\(\) \{(.*?)other =>", lib_rs, re.S)
if not m_match:
    errors.append("未在 so-env-wasm/src/lib.rs 中找到 entry match 分支")
else:
    rust_entries = set(re.findall(r'"(env-[a-z0-9-]+)"\s*=>', m_match.group(1)))
    if rust_entries != entry_names:
        errors.append(
            f"manifest 与 Rust 入口不一致: 仅 rust={sorted(rust_entries - entry_names)} "
            f"仅 manifest={sorted(entry_names - rust_entries)}"
        )

if errors:
    for err in errors:
        print("ERROR:", err, file=sys.stderr)
    sys.exit(1)

print(f"so-env manifest_rust_sync ok: {len(entries)}/32 entries, plugin.json {size}/131072 bytes")
