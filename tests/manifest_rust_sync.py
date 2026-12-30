#!/usr/bin/env python3
"""校验 manifest/entries.txt、plugin.json 与 Rust 源码中的入口名及 job 标志一致性。"""
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
entries_txt = [
    ln.strip()
    for ln in (ROOT / "manifest" / "entries.txt").read_text(encoding="utf-8").splitlines()
    if ln.strip()
]
manifest = json.loads((ROOT / "plugin.json").read_text(encoding="utf-8"))
manifest_entries = {e["name"]: e for e in manifest["runtime"]["entries"]}

errors = []
if len(entries_txt) > 32:
    errors.append(f"入口数量超宿主上限 32: {len(entries_txt)}")
if set(entries_txt) != set(manifest_entries.keys()):
    errors.append(
        f"entries.txt 与 plugin.json 不一致: "
        f"仅 txt={sorted(set(entries_txt) - set(manifest_entries))} "
        f"仅 json={sorted(set(manifest_entries) - set(entries_txt))}"
    )

lib_rs = (ROOT / "wasm-plugin" / "src" / "lib.rs").read_text(encoding="utf-8")
m_job = re.search(r"let is_job_entry = matches!\((.*?)\);", lib_rs, re.S)
if not m_job:
    errors.append("未在 lib.rs 中找到 is_job_entry 定义")
else:
    rust_jobs = set(re.findall(r'"([a-z0-9-]+)"', m_job.group(1)))
    json_jobs = {name for name, e in manifest_entries.items() if e.get("job") is True}
    if rust_jobs != json_jobs:
        errors.append(
            f"is_job_entry 与 plugin.json job:true 不一致: "
            f"仅 rust={sorted(rust_jobs - json_jobs)} "
            f"仅 json={sorted(json_jobs - rust_jobs)}"
        )

manifest_size = (ROOT / "plugin.json").stat().st_size
if manifest_size > 131072:
    errors.append(f"plugin.json 超 128 KiB 上限: {manifest_size} bytes")

if errors:
    for err in errors:
        print("ERROR:", err, file=sys.stderr)
    sys.exit(1)

print(
    f"manifest_rust_sync ok: {len(entries_txt)}/32 entries, "
    f"plugin.json {manifest_size}/131072 bytes"
)
