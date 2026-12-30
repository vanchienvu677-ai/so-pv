#!/usr/bin/env python3
"""组装并校验 so-pv 插件清单。

源文件位于 `manifest/`：
- `manifest/plugin.json`：顶层字段与 runtime（entries 留空占位）
- `manifest/entries/<name>.json`：每个入口一个文件
- `manifest/entries.txt`：入口顺序

`build` 生成压缩后的根目录 `plugin.json`（构建与安装使用）；
`check` 校验入口数量、清单体积上限、$ref、图标/图片路径、updates 配置等。
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MANIFEST_DIR = ROOT / "manifest"
MAX_ENTRIES = 32
MAX_MANIFEST_BYTES = 128 * 1024
MAX_ICONS = 64
MAX_PICTURES = 256
ICON_KEYS = ("x-solidcraft-icon", "icon")
PICTURE_KEYS = ("x-solidcraft-image", "x-solidcraft-swatch")
IMAGE_SUFFIXES = (".svg", ".png", ".jpg", ".jpeg", ".webp", ".gif")


def parse(path: Path):
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as e:
        raise SystemExit(f"{path}:{e.lineno}:{e.colno}: {e.msg}") from None


def load() -> dict:
    manifest = parse(MANIFEST_DIR / "plugin.json")
    order_path = MANIFEST_DIR / "entries.txt"
    names = order_path.read_text(encoding="utf-8").split()
    entries_dir = MANIFEST_DIR / "entries"
    if len(names) != len(set(names)):
        raise SystemExit(f"{order_path}: duplicate entry name in entries.txt")
    extras = sorted(p.stem for p in entries_dir.glob("*.json") if p.stem not in set(names))
    if extras:
        raise SystemExit(f"{entries_dir}: entry files not listed in entries.txt: {', '.join(extras)}")
    entries = []
    for name in names:
        p = entries_dir / f"{name}.json"
        if not p.exists():
            raise SystemExit(f"{p}: listed in entries.txt but the file is missing")
        entry = parse(p)
        if entry.get("name") != name:
            raise SystemExit(f"{p}: name {entry.get('name')!r} does not match file name {name!r}")
        entries.append(entry)
    manifest.setdefault("runtime", {})["entries"] = entries
    return manifest


def compact(manifest: dict) -> str:
    return json.dumps(manifest, ensure_ascii=False, separators=(",", ":"))


def walk(value, fn):
    if isinstance(value, dict):
        for k, v in value.items():
            fn(k, v)
            walk(v, fn)
    elif isinstance(value, list):
        for v in value:
            walk(v, fn)


def check(manifest: dict) -> list[str]:
    errors: list[str] = []

    def err(msg: str) -> None:
        errors.append(msg)

    if manifest.get("id") != "so-pv":
        err(f"id must be 'so-pv', got {manifest.get('id')!r}")
    version = manifest.get("version")
    if not isinstance(version, str) or not re.fullmatch(r"\d+\.\d+\.\d+", version):
        err(f"version must be major.minor.patch, got {version!r}")
    updates = manifest.get("updates")
    if not isinstance(updates, dict) or not re.fullmatch(
        r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+", str(updates.get("github", ""))
    ):
        err("updates.github must be 'owner/repo'")

    runtime = manifest.get("runtime")
    if not isinstance(runtime, dict):
        err("runtime must be an object")
        return errors
    module = runtime.get("module", "")
    if not isinstance(module, str) or not (ROOT / module).exists():
        # 构建暂存时 module 文件与清单同目录，因此这里只要求是安全文件名
        if not module or "/" in module or "\\" in module or ".." in module:
            err(f"runtime.module is not a safe file name: {module!r}")

    entries = runtime.get("entries", [])
    if not isinstance(entries, list) or not entries:
        err("runtime.entries must be a non-empty list")
        entries = []
    if len(entries) > MAX_ENTRIES:
        err(f"runtime.entries has {len(entries)} entries; limit is {MAX_ENTRIES}")
    names: set[str] = set()
    for i, entry in enumerate(entries):
        where = f"runtime.entries[{i}]"
        if not isinstance(entry, dict):
            err(f"{where}: must be an object")
            continue
        name = entry.get("name")
        if not isinstance(name, str) or not re.fullmatch(r"[a-z0-9-]+", name):
            err(f"{where}: invalid entry name {name!r}")
        elif name in names:
            err(f"{where}: duplicate entry name {name!r}")
        else:
            names.add(name)
        if entry.get("effect") not in ("read", "edit"):
            err(f"{where} ({name}): unsupported effect {entry.get('effect')!r}")
        schema = entry.get("input_schema")
        if not isinstance(schema, dict) or schema.get("type") != "object":
            err(f"{where} ({name}): input_schema must be an object schema")

    # $ref 必须都能在 $defs 找到
    defs = manifest.get("$defs", {})
    if not isinstance(defs, dict):
        err("$defs must be an object")
        defs = {}
    text = compact(manifest)
    refs = set(re.findall(r"#/\$defs/([^\"]+)", text))
    for ref in sorted(refs):
        if ref not in defs:
            err(f"unresolved $ref: #/$defs/{ref}")
    for name in sorted(set(defs) - refs):
        err(f"unused $defs/{name}")
    seen_defs: dict[str, str] = {}
    for name, value in defs.items():
        canonical = json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":"))
        if canonical in seen_defs:
            err(f"duplicate $defs/{name} (same as $defs/{seen_defs[canonical]})")
        else:
            seen_defs[canonical] = name

    # 图标/图片引用必须存在且不越界，数量不超过宿主上限（图标 ≤64，色块/图片合计 ≤256）
    icons: set[str] = set()
    pictures: set[str] = set()

    def visit(key, value):
        if key not in ICON_KEYS and key not in PICTURE_KEYS:
            return
        if not isinstance(value, str) or not value.lower().endswith(IMAGE_SUFFIXES):
            return
        rel = value.strip()
        if rel.startswith(("http://", "https://", "data:")) or "<" in rel:
            return
        p = (ROOT / rel).resolve()
        try:
            p.relative_to(ROOT.resolve())
        except ValueError:
            err(f"{key}: path escapes package root: {rel}")
            return
        if not p.exists():
            err(f"{key}: missing file {rel}")
        (icons if key in ICON_KEYS else pictures).add(rel)

    walk(manifest, visit)
    if len(icons) > MAX_ICONS:
        err(f"package references {len(icons)} distinct icons; limit is {MAX_ICONS}")
    if len(pictures) > MAX_PICTURES:
        err(f"package references {len(pictures)} distinct swatches/pictures; limit is {MAX_PICTURES}")

    size = len(compact(manifest).encode("utf-8"))
    if size > MAX_MANIFEST_BYTES:
        err(f"compact manifest is {size} bytes; limit is {MAX_MANIFEST_BYTES} bytes")
    return errors


def cmd_build(args) -> int:
    manifest = load()
    errors = check(manifest)
    if errors:
        for e in errors:
            print(f"error: {e}", file=sys.stderr)
        return 1
    out = Path(args.out) if args.out else ROOT / "plugin.json"
    out.write_text(compact(manifest), encoding="utf-8")
    print(
        f"manifest built: {out} ({out.stat().st_size} bytes, "
        f"{len(manifest['runtime']['entries'])} entries, version {manifest['version']})"
    )
    return 0


def cmd_check(args) -> int:
    if args.manifest:
        path = Path(args.manifest)
        manifest = parse(path)
        # 暂存包中的 plugin.json 是已组装好的完整清单
        size = len(compact(manifest).encode("utf-8"))
    else:
        manifest = load()
        size = len(compact(manifest).encode("utf-8"))
    errors = check(manifest)
    if errors:
        for e in errors:
            print(f"error: {e}", file=sys.stderr)
        return 1
    entries = len(manifest.get("runtime", {}).get("entries", []))
    print(
        f"manifest ok: id={manifest.get('id')} version={manifest.get('version')} "
        f"entries={entries} size={size}/{MAX_MANIFEST_BYTES} "
        f"updates={manifest.get('updates', {}).get('github')}"
    )
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    sub = ap.add_subparsers(dest="cmd", required=True)
    b = sub.add_parser("build", help="assemble compact plugin.json")
    b.add_argument("--out", help="output path (default: repo root plugin.json)")
    b.set_defaults(func=cmd_build)
    c = sub.add_parser("check", help="validate manifest")
    c.add_argument("--manifest", help="check an assembled plugin.json instead of manifest/ sources")
    c.set_defaults(func=cmd_check)
    args = ap.parse_args()
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main())