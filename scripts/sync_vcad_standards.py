#!/usr/bin/env python3
"""Sync official Chinese & ASME standard parts JSON data from VcAD (vesselcad-rs)
into compact, O(log n) binary-searchable Rust static tables in so-pv/wasm-plugin/src/.

Usage:
    python3 scripts/sync_vcad_standards.py [--vcad-dir /path/to/vesselcad-rs/assets/standards]
"""

from __future__ import annotations

import argparse
import json
import os
import sys
from pathlib import Path

DEFAULT_VCAD_DIR = Path(
    "/Users/apple/Desktop/开发工作区/压力容器/vesselcad-rs/assets/standards"
)
REPO_ROOT = Path(__file__).resolve().parent.parent
SRC_DIR = REPO_ROOT / "wasm-plugin" / "src"

STD_HG20592 = 0
STD_HG20615 = 1
STD_HG20623A = 2
STD_HG20623B = 3

FTYPE_WN = 0
FTYPE_SO = 1
FTYPE_PL = 2
FTYPE_IF = 3
FTYPE_SW = 4
FTYPE_TH = 5
FTYPE_LFSE = 6
FTYPE_PJSE = 7
FTYPE_BL = 8
FTYPE_LWN = 9

SHEET_MAP: list[tuple[str, int, dict[str, int]]] = [
    (
        "HGT20592-2009法兰数据.json",
        STD_HG20592,
        {
            "20592板式平焊(PL)": FTYPE_PL,
            "20592带颈平焊(SO)": FTYPE_SO,
            "20592带颈对焊(WN)": FTYPE_WN,
            "20592整体(IF)": FTYPE_IF,
            "20592承插焊(SW)": FTYPE_SW,
            "20592螺纹(Th)": FTYPE_TH,
            "20592对焊环松套(LFSE)": FTYPE_LFSE,
            "20592平焊环松套(PJ/SE)": FTYPE_PJSE,
            "20592法兰盖(BL)": FTYPE_BL,
        },
    ),
    (
        "20615-2009法兰数据.json",
        STD_HG20615,
        {
            "20615带颈平焊(SO)": FTYPE_SO,
            "WN": FTYPE_WN,
            "LWN": FTYPE_LWN,
            "20615整体(IF)": FTYPE_IF,
            "20615承插焊(SW)": FTYPE_SW,
            "20615螺纹(Th)": FTYPE_TH,
            "20615对焊环松套(LFSE)": FTYPE_LFSE,
            "BL": FTYPE_BL,
        },
    ),
    (
        "HG20623A-2009法兰数据.json",
        STD_HG20623A,
        {
            "HG20623A-WN": FTYPE_WN,
            "HG20623A-BL": FTYPE_BL,
        },
    ),
    (
        "HG20623B-2009法兰数据.json",
        STD_HG20623B,
        {
            "HG20623B-WN": FTYPE_WN,
            "HG20623B-BL": FTYPE_BL,
        },
    ),
]


def num(val, default: float = 0.0) -> float:
    if val is None:
        return default
    if isinstance(val, (int, float)):
        return float(val)
    s = str(val).strip()
    if not s or s in ("-", "—", "/", "无", "None", "null"):
        return default
    # Handle strings like "2.0" or "185" or "2/3"
    try:
        return float(s)
    except ValueError:
        return default


def first_num(row: dict, keys: tuple[str, ...], default: float = 0.0) -> float:
    for k in keys:
        if k in row:
            v = num(row[k], -1.0)
            if v >= 0.0:
                return v
    return default


def fmt_f32(v: float) -> str:
    if abs(v - round(v)) < 1e-6:
        return f"{round(v)}.0"
    return f"{v:.4f}".rstrip("0").rstrip(".")


def build_flange_table(vcad_dir: Path) -> list[tuple]:
    records: dict[tuple[int, int, int, int], tuple] = {}
    total_raw = 0
    for filename, std_code, sheets in SHEET_MAP:
        path = vcad_dir / filename
        if not path.exists():
            raise FileNotFoundError(f"Missing VcAD flange JSON: {path}")
        data = json.loads(path.read_text(encoding="utf-8"))
        for sheet_name, ftype_code in sheets.items():
            rows = data.get(sheet_name)
            if not isinstance(rows, list):
                raise KeyError(f"Sheet {sheet_name!r} not found in {filename}")
            for row in rows:
                total_raw += 1
                rating = first_num(row, ("公称压力PN", "公称压力Class"), 0.0)
                dn = first_num(row, ("公称尺寸DN",), 0.0)
                od = first_num(row, ("法兰外径D",), 0.0)
                thick = first_num(row, ("法兰厚度C", "法兰盖厚度C"), 0.0)
                total_h = first_num(row, ("法兰高度H", "对焊环高度h"), 0.0)
                hub_h = max(total_h - thick, 0.0) if total_h > thick else 0.0
                if ftype_code in (FTYPE_PL, FTYPE_BL):
                    hub_h = 0.0
                hub_od = first_num(
                    row, ("法兰颈大端NA", "法兰颈大端N", "法兰颈N", "法兰颈大端NB"), 0.0
                )
                bolt_circle = first_num(row, ("螺栓孔中心圆直径K",), 0.0)
                bolt_hole = first_num(row, ("螺栓孔直径L",), 0.0)
                bolt_count = int(round(first_num(row, ("螺栓孔数量n",), 0.0)))
                rf_od = first_num(
                    row,
                    ("RF密封面尺寸d", "密封面尺寸(RF)d", "对焊环外径d", "焊环外径d"),
                    0.0,
                )
                rf_h = first_num(
                    row,
                    ("RF密封面尺寸f1", "密封面尺寸(RF)f1", "密封面尺寸f1"),
                    2.0,
                )
                if rf_h <= 0.0:
                    rf_h = 2.0
                # HG/T 20615-2009 表 3.2.5-1 / HG/T 20623-2009 表 3.2.7-1、7-2：
                # 突面高度 ≤Class300 为 f1=2 mm，≥Class600 为 f2=7 mm（源 JSON 部分行简记为 2.0）
                if std_code in (STD_HG20615, STD_HG20623A, STD_HG20623B) and rating >= 600.0:
                    rf_h = 7.0
                mass = first_num(row, ("法兰质量kg", "质量kg", "松套PJ质量kg"), 0.0)

                if rating <= 0.0 or dn <= 0.0 or od <= 0.0:
                    continue

                key = (std_code, ftype_code, int(round(rating * 10)), int(round(dn)))
                records[key] = (
                    std_code,
                    ftype_code,
                    int(round(rating * 10)),
                    int(round(dn)),
                    od,
                    thick,
                    hub_h,
                    hub_od,
                    bolt_circle,
                    bolt_hole,
                    bolt_count,
                    rf_od,
                    rf_h,
                    mass,
                )

    # 针对 VcAD 源 JSON 与国标原表已知录入/印刷误差的显式后处理补丁表：
    # key = (std_code, ftype_code, rating_x10, dn_mm) -> {field_idx: corrected_value}
    # 索引约定：4=od_mm, 5=thickness_mm, 6=hub_height_mm, 7=hub_od_mm, 8=bolt_circle_mm,
    #           9=bolt_hole_mm, 10=bolt_count, 11=rf_od_mm, 13=mass_kg
    post_sync_patches = {
        # 1) HG/T 20592-2009 IF PN25 DN350：表 8.2.4-4 原表 118（按用户指示按标准执行，取 118）
        (STD_HG20592, FTYPE_IF, 250, 350): {7: 118.0},
        # 2) HG/T 20615-2009 BL Class 2500 DN15：国标表 E-6 原印 13.18（7 lb 误植），理论应为 3.18 kg
        (STD_HG20615, FTYPE_BL, 25000, 15): {13: 3.18},
        # 3) HG/T 20623A-2009 Class 600 DN1050 (42") WN/BL：ASME B16.47 Series A 42" 螺栓由 2¼" 升档至 2½"，标准螺栓数为 28 颗而非 32 颗
        (STD_HG20623A, FTYPE_WN, 6000, 1050): {10: 28},
        (STD_HG20623A, FTYPE_BL, 6000, 1050): {10: 28},
        # 4) HG/T 20623A-2009 BL Class 600 DN1250：JSON 缺小数点录成 349436.0，实为 3494.4 kg；
        #    表 7.0.1-3 DN1250 螺栓数 28（JSON 32）
        (STD_HG20623A, FTYPE_BL, 6000, 1250): {10: 28, 13: 3494.4},
        # 5) HG/T 20623B-2009 WN/BL Class 600 DN800~DN900：JSON 缺小数点(9842.0)且后续两行 K 串行错位
        (STD_HG20623B, FTYPE_WN, 6000, 800): {8: 984.2},
        (STD_HG20623B, FTYPE_WN, 6000, 850): {8: 1054.1},
        (STD_HG20623B, FTYPE_WN, 6000, 900): {8: 1104.9},
        (STD_HG20623B, FTYPE_BL, 6000, 800): {8: 984.2},
        (STD_HG20623B, FTYPE_BL, 6000, 850): {8: 1054.1},
        (STD_HG20623B, FTYPE_BL, 6000, 900): {8: 1104.9},
        # 6) HG/T 20592-2009 SO 法兰：源 JSON 的 H/C 与表 8.2.2-1/2/3 不符
        #    PN6 DN250：表 8.2.2-1 C=22、H=44 → hub_h=22（源 JSON C=20、H=44）
        (STD_HG20592, FTYPE_SO, 60, 250): {5: 22.0, 6: 22.0},
        #    PN10/PN16 DN50：表 8.2.2-2/3 C=18、H=28 → hub_h=10（源 JSON H=32）
        (STD_HG20592, FTYPE_SO, 100, 50): {6: 10.0},
        (STD_HG20592, FTYPE_SO, 160, 50): {6: 10.0},
        # 7) HG/T 20592-2009 BL PN2.5 法兰盖厚度 C：源 JSON DN32~DN1000 误用 PN6 表 8.2.9-2 数值，
        #    按表 8.2.9-1（p66/印刷页 68）逐行更正
        (STD_HG20592, FTYPE_BL, 25, 32): {5: 16.0},
        (STD_HG20592, FTYPE_BL, 25, 40): {5: 16.0},
        (STD_HG20592, FTYPE_BL, 25, 50): {5: 16.0},
        (STD_HG20592, FTYPE_BL, 25, 65): {5: 16.0},
        (STD_HG20592, FTYPE_BL, 25, 80): {5: 18.0},
        (STD_HG20592, FTYPE_BL, 25, 100): {5: 18.0},
        (STD_HG20592, FTYPE_BL, 25, 125): {5: 20.0},
        (STD_HG20592, FTYPE_BL, 25, 150): {5: 20.0},
        (STD_HG20592, FTYPE_BL, 25, 200): {5: 22.0},
        (STD_HG20592, FTYPE_BL, 25, 250): {5: 24.0},
        (STD_HG20592, FTYPE_BL, 25, 300): {5: 24.0},
        (STD_HG20592, FTYPE_BL, 25, 350): {5: 26.0},
        (STD_HG20592, FTYPE_BL, 25, 400): {5: 28.0},
        (STD_HG20592, FTYPE_BL, 25, 450): {5: 30.0},
        (STD_HG20592, FTYPE_BL, 25, 500): {5: 30.0},
        (STD_HG20592, FTYPE_BL, 25, 600): {5: 32.0},
        (STD_HG20592, FTYPE_BL, 25, 700): {5: 36.0},
        (STD_HG20592, FTYPE_BL, 25, 800): {5: 38.0},
        (STD_HG20592, FTYPE_BL, 25, 900): {5: 40.0},
        (STD_HG20592, FTYPE_BL, 25, 1000): {5: 42.0},
        # 8) HG/T 20592-2009 WN/IF PN16 DN1600/1800：表 8.2.3-2 / 8.2.4-3 螺栓孔直径 L=56（JSON 55）
        (STD_HG20592, FTYPE_WN, 160, 1600): {9: 56.0},
        (STD_HG20592, FTYPE_WN, 160, 1800): {9: 56.0},
        (STD_HG20592, FTYPE_IF, 160, 1600): {9: 56.0},
        (STD_HG20592, FTYPE_IF, 160, 1800): {9: 56.0},
        # 9) HG/T 20592-2009 IF PN6 DN600：表 8.2.4-1 法兰厚度 C=30（JSON 24）
        (STD_HG20592, FTYPE_IF, 60, 600): {5: 30.0},
        # 10) HG/T 20592-2009 IF PN25 DN700~DN1200：表 3.2.5-1 密封面 d=820/930/1030/1140/1350（JSON 缺列）
        (STD_HG20592, FTYPE_IF, 250, 700): {11: 820.0},
        (STD_HG20592, FTYPE_IF, 250, 800): {11: 930.0},
        (STD_HG20592, FTYPE_IF, 250, 900): {11: 1030.0},
        (STD_HG20592, FTYPE_IF, 250, 1000): {11: 1140.0},
        (STD_HG20592, FTYPE_IF, 250, 1200): {11: 1350.0},
        # 10b) HG/T 20615-2009 LFSE Class150 DN200：表 8.2.7-1 螺栓中心圆 K=298.58（JSON 舍入为 298.5）
        (STD_HG20615, FTYPE_LFSE, 1500, 200): {8: 298.58},
        # 11) HG/T 20623A-2009 Class 300 DN1150/1350/1400 与 Class 600 DN1250 WN/BL：
        #     表 7.0.1-2 / 7.0.1-3 螺栓数 28（JSON 32）
        (STD_HG20623A, FTYPE_WN, 3000, 1150): {10: 28},
        (STD_HG20623A, FTYPE_WN, 3000, 1350): {10: 28},
        (STD_HG20623A, FTYPE_WN, 3000, 1400): {10: 28},
        (STD_HG20623A, FTYPE_WN, 6000, 1250): {10: 28},
        (STD_HG20623A, FTYPE_BL, 3000, 1150): {10: 28},
        (STD_HG20623A, FTYPE_BL, 3000, 1350): {10: 28},
        (STD_HG20623A, FTYPE_BL, 3000, 1400): {10: 28},
    }
    patched_count = 0
    for key, fixes in post_sync_patches.items():
        if key not in records:
            raise KeyError(f"Post-sync patch target missing from parsed JSON: {key}")
        row_list = list(records[key])
        for idx, val in fixes.items():
            row_list[idx] = val
        records[key] = tuple(row_list)
        patched_count += 1
    print(f"[flanges] applied {patched_count} post-sync standard errata patches")

    sorted_rows = [records[k] for k in sorted(records.keys())]
    print(
        f"[flanges] parsed {total_raw} raw rows -> {len(sorted_rows)} unique sorted records"
    )
    return sorted_rows


def emit_flange_rs(rows: list[tuple], out_path: Path) -> None:
    lines = [
        "//! Auto-generated by `scripts/sync_vcad_standards.py` from VcAD official standard JSONs.",
        "//!",
        "//! Sources:",
        "//! - HG/T 20592-2009 (PN series: PL/SO/WN/IF/SW/Th/LFSE/PJ-SE/BL)",
        "//! - HG/T 20615-2009 (Class series: SO/WN/LWN/IF/SW/Th/LFSE/BL)",
        "//! - HG/T 20623A-2009 (Large-diameter Series A: WN/BL, DN650..DN1500)",
        "//! - HG/T 20623B-2009 (Large-diameter Series B: WN/BL, DN650..DN1500)",
        "",
        "#![allow(dead_code)]",
        "",
        "pub const STD_HG20592: u8 = 0;",
        "pub const STD_HG20615: u8 = 1;",
        "pub const STD_HG20623A: u8 = 2;",
        "pub const STD_HG20623B: u8 = 3;",
        "",
        "pub const FTYPE_WN: u8 = 0;",
        "pub const FTYPE_SO: u8 = 1;",
        "pub const FTYPE_PL: u8 = 2;",
        "pub const FTYPE_IF: u8 = 3;",
        "pub const FTYPE_SW: u8 = 4;",
        "pub const FTYPE_TH: u8 = 5;",
        "pub const FTYPE_LFSE: u8 = 6;",
        "pub const FTYPE_PJSE: u8 = 7;",
        "pub const FTYPE_BL: u8 = 8;",
        "pub const FTYPE_LWN: u8 = 9;",
        "",
        "#[derive(Debug, Clone, Copy)]",
        "pub struct VcadFlangeRec {",
        "    pub std_code: u8,",
        "    pub ftype_code: u8,",
        "    pub rating_x10: u16,",
        "    pub dn_mm: u16,",
        "    pub od_mm: f32,",
        "    pub thickness_mm: f32,",
        "    pub hub_height_mm: f32,",
        "    pub hub_od_mm: f32,",
        "    pub bolt_circle_mm: f32,",
        "    pub bolt_hole_mm: f32,",
        "    pub bolt_count: u8,",
        "    pub rf_od_mm: f32,",
        "    pub rf_height_mm: f32,",
        "    pub mass_kg: f32,",
        "}",
        "",
        "#[allow(clippy::too_many_arguments)]",
        "const fn rec(",
        "    std_code: u8,",
        "    ftype_code: u8,",
        "    rating_x10: u16,",
        "    dn_mm: u16,",
        "    od_mm: f32,",
        "    thickness_mm: f32,",
        "    hub_height_mm: f32,",
        "    hub_od_mm: f32,",
        "    bolt_circle_mm: f32,",
        "    bolt_hole_mm: f32,",
        "    bolt_count: u8,",
        "    rf_od_mm: f32,",
        "    rf_height_mm: f32,",
        "    mass_kg: f32,",
        ") -> VcadFlangeRec {",
        "    VcadFlangeRec {",
        "        std_code,",
        "        ftype_code,",
        "        rating_x10,",
        "        dn_mm,",
        "        od_mm,",
        "        thickness_mm,",
        "        hub_height_mm,",
        "        hub_od_mm,",
        "        bolt_circle_mm,",
        "        bolt_hole_mm,",
        "        bolt_count,",
        "        rf_od_mm,",
        "        rf_height_mm,",
        "        mass_kg,",
        "    }",
        "}",
        "",
        "/// Parse a flange standard identifier into a VcAD standard code.",
        "pub fn parse_std_code(standard: &str, is_class: bool, dn_mm: f64) -> Option<u8> {",
        "    let s = standard.trim().to_ascii_uppercase();",
        "    if s.contains(\"20623B\") || (s.contains(\"20623\") && s.contains(\"B\")) || s.contains(\"B16.47B\") || (s.contains(\"B16.47\") && s.contains(\"SERIES B\")) {",
        "        return Some(STD_HG20623B);",
        "    }",
        "    if s.contains(\"20623A\") || s.contains(\"20623\") || s.contains(\"B16.47\") {",
        "        return Some(STD_HG20623A);",
        "    }",
        "    if s.contains(\"20615\") || s.contains(\"B16.5\") || s.contains(\"9124.2\") {",
        "        return Some(if dn_mm > 600.0 { STD_HG20623A } else { STD_HG20615 });",
        "    }",
        "    if s.contains(\"20592\") || s.contains(\"9124.1\") || s.contains(\"9124\") || s.contains(\"SH/T 3406\") {",
        "        if is_class {",
        "            return Some(if dn_mm > 600.0 { STD_HG20623A } else { STD_HG20615 });",
        "        }",
        "        return Some(STD_HG20592);",
        "    }",
        "    if is_class {",
        "        Some(if dn_mm > 600.0 { STD_HG20623A } else { STD_HG20615 })",
        "    } else {",
        "        Some(STD_HG20592)",
        "    }",
        "}",
        "",
        "/// Parse a flange type string (WN/SO/PL/IF/SW/TH/LFSE/PJSE/BL/LWN) into its code.",
        "pub fn parse_ftype_code(flange_type: &str) -> Option<u8> {",
        "    match flange_type.trim().to_ascii_uppercase().as_str() {",
        "        \"WN\" | \"WELD_NECK\" | \"带颈对焊\" => Some(FTYPE_WN),",
        "        \"LWN\" | \"LONG_WELD_NECK\" | \"长高颈\" => Some(FTYPE_LWN),",
        "        \"SO\" | \"SLIP_ON\" | \"带颈平焊\" => Some(FTYPE_SO),",
        "        \"PL\" | \"PLATE\" | \"板式平焊\" => Some(FTYPE_PL),",
        "        \"IF\" | \"INTEGRAL\" | \"整体\" => Some(FTYPE_IF),",
        "        \"SW\" | \"SOCKET_WELD\" | \"承插焊\" => Some(FTYPE_SW),",
        "        \"TH\" | \"THREADED\" | \"螺纹\" => Some(FTYPE_TH),",
        "        \"LFSE\" | \"PJ/RJ\" | \"对焊环松套\" => Some(FTYPE_LFSE),",
        "        \"PJ/SE\" | \"PJSE\" | \"平焊环松套\" => Some(FTYPE_PJSE),",
        "        \"BL\" | \"BLIND\" | \"法兰盖\" => Some(FTYPE_BL),",
        "        _ => None,",
        "    }",
        "}",
        "",
        "/// Parse a pressure rating string like `\"PN16\"`, `\"PN2.5\"`, `\"Class 300\"`, `\"CL150\"` -> `(rating_x10, is_class)`.",
        "pub fn parse_rating_x10(rating: &str) -> Option<(u16, bool)> {",
        "    let s = rating.trim().to_ascii_uppercase();",
        "    let is_class = s.contains(\"CLASS\") || s.starts_with(\"CL\");",
        "    let num_str: String = s",
        "        .chars()",
        "        .skip_while(|c| !c.is_ascii_digit())",
        "        .take_while(|c| c.is_ascii_digit() || *c == '.')",
        "        .collect();",
        "    let v: f64 = num_str.parse().ok()?;",
        "    if v <= 0.0 {",
        "        return None;",
        "    }",
        "    Some(((v * 10.0).round() as u16, is_class))",
        "}",
        "",
        "/// Exact O(log n) lookup by `(std_code, ftype_code, rating_x10, dn_mm)`.",
        "pub fn lookup(std_code: u8, ftype_code: u8, rating_x10: u16, dn_mm: u16) -> Option<&'static VcadFlangeRec> {",
        "    let key = (std_code, ftype_code, rating_x10, dn_mm);",
        "    VCAD_FLANGES",
        "        .binary_search_by_key(&key, |r| (r.std_code, r.ftype_code, r.rating_x10, r.dn_mm))",
        "        .ok()",
        "        .map(|idx| &VCAD_FLANGES[idx])",
        "}",
        "",
        "/// Exact DN match first; if between nominal DNs within the same `(std, ftype, rating)`,",
        "/// returns the nearest DN record (only when within 25% of target DN).",
        "pub fn lookup_nearest_dn(std_code: u8, ftype_code: u8, rating_x10: u16, dn_mm: f64) -> Option<&'static VcadFlangeRec> {",
        "    let target_dn = dn_mm.round().clamp(1.0, u16::MAX as f64) as u16;",
        "    if let Some(exact) = lookup(std_code, ftype_code, rating_x10, target_dn) {",
        "        return Some(exact);",
        "    }",
        "    let start = VCAD_FLANGES.partition_point(|r| (r.std_code, r.ftype_code, r.rating_x10) < (std_code, ftype_code, rating_x10));",
        "    let end = VCAD_FLANGES.partition_point(|r| (r.std_code, r.ftype_code, r.rating_x10) <= (std_code, ftype_code, rating_x10));",
        "    if start >= end {",
        "        return None;",
        "    }",
        "    let slice = &VCAD_FLANGES[start..end];",
        "    let best = slice",
        "        .iter()",
        "        .min_by(|a, b| {",
        "            let da = (a.dn_mm as f64 - dn_mm).abs();",
        "            let db = (b.dn_mm as f64 - dn_mm).abs();",
        "            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)",
        "        })?;",
        "    if (best.dn_mm as f64 - dn_mm).abs() <= (dn_mm * 0.25).max(15.0) {",
        "        Some(best)",
        "    } else {",
        "        None",
        "    }",
        "}",
        "",
        f"pub const VCAD_FLANGE_COUNT: usize = {len(rows)};",
        "",
        "pub static VCAD_FLANGES: &[VcadFlangeRec] = &[",
    ]
    for r in rows:
        (
            std_c,
            ft_c,
            rat_x10,
            dn,
            od,
            thick,
            hub_h,
            hub_od,
            bc,
            bh,
            bn,
            rf_od,
            rf_h,
            mass,
        ) = r
        lines.append(
            f"    rec({std_c}, {ft_c}, {rat_x10}, {dn}, "
            f"{fmt_f32(od)}, {fmt_f32(thick)}, {fmt_f32(hub_h)}, {fmt_f32(hub_od)}, "
            f"{fmt_f32(bc)}, {fmt_f32(bh)}, {bn}, {fmt_f32(rf_od)}, {fmt_f32(rf_h)}, {fmt_f32(mass)}),"
        )
    lines.append("];")
    lines.append("")
    out_path.write_text("\n".join(lines), encoding="utf-8")
    print(f"[flanges] wrote {out_path} ({out_path.stat().st_size:,} bytes)")


def emit_platform_rs(vcad_dir: Path, out_path: Path) -> None:
    src = vcad_dir / "设备平台标准图_D-CV510901C.json"
    if not src.exists():
        raise FileNotFoundError(f"Missing VcAD platform JSON: {src}")
    raw = json.loads(src.read_text(encoding="utf-8"))
    d = raw["standards"][0] if "standards" in raw else raw
    lad = d["ladder"]
    cage = d["cage"]
    lug = d["lugCenter"]
    brk = d["bracket"]
    plat = d["platform"]
    gate = d["gate"]

    def f64(v) -> str:
        val = float(v)
        if abs(val - round(val)) < 1e-6:
            return f"{round(val)}.0"
        return f"{val}"

    text = f"""//! Auto-generated by `scripts/sync_vcad_standards.py` from `设备平台标准图_D-CV510901C.json`.
//!
//! Reference: SEI 标准图 `D-CV510901C-2024`（钢直梯、护笼、操作平台及支承件标准尺寸，单位 mm）。

#![allow(dead_code)]

pub const PLATFORM_STD_CODE: &str = "D-CV510901C-2024";

#[derive(Debug, Clone, Copy)]
pub struct SeiLadderDims {{
    pub rail_depth_mm: f64,
    pub rail_thick_mm: f64,
    pub width_mm: f64,
    pub rung_spacing_mm: f64,
    pub rung_diameter_mm: f64,
    pub handrail_diameter_mm: f64,
    pub handrail_wall_mm: f64,
    /// GB 4053.3-2025（2027-01-01 实施；此前 2009 版仍有效）：2m ≤ H < 20m 时扶手/护栏高度（≥1050 mm）。
    pub handrail_height_mm: f64,
    /// GB 4053.3-2025：标高 H ≥ 20m 时扶手/护栏高度（≥1200 mm）。
    pub handrail_height_high_mm: f64,
}}

#[derive(Debug, Clone, Copy)]
pub struct SeiCageDims {{
    pub hoop_height_mm: f64,
    pub hoop_thick_mm: f64,
    pub rod_length_mm: f64,
    pub rod_thick_mm: f64,
    /// GB 4053.1-2025 6.4.1：护笼内侧宽度/直径（650~800 mm，取 700 mm）。
    pub width_mm: f64,
    /// GB 4053.1-2025 6.4.1：踏棍中心线起护笼内侧深度（650~800 mm，取 700 mm）。
    pub depth_mm: f64,
    pub hoop_spacing_mm: f64,
    pub rod_spacing_mm: f64,
    /// GB 4053.1-2025 6.6：护笼底部距基准面高度（2100~3000 mm）。
    pub start_height_mm: f64,
}}

#[derive(Debug, Clone, Copy)]
pub struct SeiPlatformDims {{
    pub tread_depth_mm: f64,
    pub width_extra_mm: f64,
    pub opening_clearance_mm: f64,
    pub edge_angle_leg_mm: f64,
    pub edge_angle_thick_mm: f64,
    pub grating_bar_pitch_mm: f64,
    pub grating_bar_thick_mm: f64,
    pub grating_bar_height_mm: f64,
    pub grating_cross_pitch_mm: f64,
    pub grating_cross_thick_mm: f64,
    pub grating_cross_height_mm: f64,
    pub grating_offset_mm: f64,
    /// GB 4053.3-2025 5.1（2027-01-01 实施）：2m ≤ H < 20m 护栏高度 ≥1050 mm。
    pub rail_height_mm: f64,
    /// GB 4053.3-2025 5.1：标高 H ≥ 20m 护栏高度 ≥1200 mm。
    pub rail_height_high_mm: f64,
    /// GB 4053.3-2025：平台踢脚板高度 ≥100 mm。
    pub toeboard_height_mm: f64,
    pub post_spacing_mm: f64,
    pub rail_tube_diameter_mm: f64,
    pub rail_tube_wall_mm: f64,
}}

/// 按 GB 4053.3-2025 5.1（2027-01-01 实施；此前 GB 4053.3-2009 仍有效）根据临空高度（mm）返回强制护栏高度：
/// 临空高度 `< 2000 mm` 取 `900 mm`，`2000 ≤ H < 20000 mm` 取 `1050 mm`，`≥ 20000 mm` 取 `1200 mm`。
pub const fn gb4053_rail_height_mm(elevation_mm: f64) -> f64 {{
    if elevation_mm < 2000.0 {{
        900.0
    }} else if elevation_mm >= 20_000.0 {{
        1200.0
    }} else {{
        1050.0
    }}
}}

#[derive(Debug, Clone, Copy)]
pub struct SeiBracketDims {{
    pub plate_width_mm: f64,
    pub plate_thick_mm: f64,
    pub side_height_mm: f64,
    pub side_thick_mm: f64,
    pub bolt_spacing_mm: f64,
    pub bolt_diameter_mm: f64,
}}

#[derive(Debug, Clone, Copy)]
pub struct SeiLugCenterDims {{
    pub pad_diameter_mm: f64,
    pub pad_thick_mm: f64,
    pub tube_diameter_mm: f64,
    pub tube_wall_mm: f64,
    pub end_width_mm: f64,
    pub end_height_mm: f64,
    pub end_thick_mm: f64,
    pub plate_width_mm: f64,
    pub plate_height_mm: f64,
    pub plate_thick_mm: f64,
    pub bolt_diameter_mm: f64,
    pub bolt_half_spacing_mm: f64,
    pub end_offset_mm: f64,
    pub u_plate_len_mm: f64,
    pub u_plate_thick_mm: f64,
    pub u_plate_gap_mm: f64,
}}

#[derive(Debug, Clone, Copy)]
pub struct SeiGateDims {{
    pub width_reduction_mm: f64,
    pub tube_diameter_mm: f64,
    pub tube_wall_mm: f64,
    pub height_mm: f64,
}}

pub const SEI_LADDER: SeiLadderDims = SeiLadderDims {{
    rail_depth_mm: {f64(lad["railDepth"])},
    rail_thick_mm: {f64(lad["railThick"])},
    width_mm: {f64(lad["width"])},
    rung_spacing_mm: {f64(lad["rungSpacing"])},
    rung_diameter_mm: {f64(lad["rungDiameter"])},
    handrail_diameter_mm: {f64(lad["handrailDiameter"])},
    handrail_wall_mm: {f64(lad["handrailWall"])},
    handrail_height_mm: {f64(lad["handrailHeight"])},
    handrail_height_high_mm: 1200.0,
}};

/// GB 4053.1-2025 6.3（2027-01-01 实施）：水平笼箍截面不小于 50 mm×6 mm 扁钢，立杆不小于 40 mm×5 mm。
/// 源 JSON 的笼箍 40×5 不满足 2025 版最小截面，此处强制取 50×6。
pub const SEI_CAGE: SeiCageDims = SeiCageDims {{
    hoop_height_mm: 50.0,
    hoop_thick_mm: 6.0,
    rod_length_mm: {f64(cage["rodLength"])},
    rod_thick_mm: {f64(cage["rodThick"])},
    width_mm: 700.0,
    depth_mm: {f64(cage["depth"])},
    hoop_spacing_mm: {f64(cage["hoopSpacing"])},
    rod_spacing_mm: {f64(cage["rodSpacing"])},
    start_height_mm: 2100.0,
}};

pub const SEI_PLATFORM: SeiPlatformDims = SeiPlatformDims {{
    tread_depth_mm: {f64(plat["treadDepth"])},
    width_extra_mm: {f64(plat["widthExtra"])},
    opening_clearance_mm: {f64(plat["openingClearance"])},
    edge_angle_leg_mm: {f64(plat["edgeAngleLeg"])},
    edge_angle_thick_mm: {f64(plat["edgeAngleThick"])},
    grating_bar_pitch_mm: {f64(plat["gratingBarPitch"])},
    grating_bar_thick_mm: {f64(plat["gratingBarThick"])},
    grating_bar_height_mm: {f64(plat["gratingBarHeight"])},
    grating_cross_pitch_mm: {f64(plat["gratingCrossPitch"])},
    grating_cross_thick_mm: {f64(plat["gratingCrossThick"])},
    grating_cross_height_mm: {f64(plat["gratingCrossHeight"])},
    grating_offset_mm: {f64(plat["gratingOffset"])},
    rail_height_mm: {f64(plat["railHeight"])},
    rail_height_high_mm: 1200.0,
    toeboard_height_mm: 100.0,
    post_spacing_mm: {f64(plat["postSpacing"])},
    rail_tube_diameter_mm: {f64(plat["railTubeDiameter"])},
    rail_tube_wall_mm: {f64(plat["railTubeWall"])},
}};

pub const SEI_BRACKET: SeiBracketDims = SeiBracketDims {{
    plate_width_mm: {f64(brk["plateWidth"])},
    plate_thick_mm: {f64(brk["plateThick"])},
    side_height_mm: {f64(brk["sideHeight"])},
    side_thick_mm: {f64(brk["sideThick"])},
    bolt_spacing_mm: {f64(brk["boltSpacing"])},
    bolt_diameter_mm: {f64(brk["boltDiameter"])},
}};

pub const SEI_LUG_CENTER: SeiLugCenterDims = SeiLugCenterDims {{
    pad_diameter_mm: {f64(lug["padDiameter"])},
    pad_thick_mm: {f64(lug["padThick"])},
    tube_diameter_mm: {f64(lug["tubeDiameter"])},
    tube_wall_mm: {f64(lug["tubeWall"])},
    end_width_mm: {f64(lug["endWidth"])},
    end_height_mm: {f64(lug["endHeight"])},
    end_thick_mm: {f64(lug["endThick"])},
    plate_width_mm: {f64(lug["plateWidth"])},
    plate_height_mm: {f64(lug["plateHeight"])},
    plate_thick_mm: {f64(lug["plateThick"])},
    bolt_diameter_mm: {f64(lug["boltDiameter"])},
    bolt_half_spacing_mm: {f64(lug["boltHalfSpacing"])},
    end_offset_mm: {f64(lug["endOffset"])},
    u_plate_len_mm: {f64(lug["uPlateLen"])},
    u_plate_thick_mm: {f64(lug["uPlateThick"])},
    u_plate_gap_mm: {f64(lug["uPlateGap"])},
}};

pub const SEI_GATE: SeiGateDims = SeiGateDims {{
    width_reduction_mm: {f64(gate["widthReduction"])},
    tube_diameter_mm: {f64(gate["tubeDiameter"])},
    tube_wall_mm: {f64(gate["tubeWall"])},
    height_mm: {f64(gate["height"])},
}};
"""
    out_path.write_text(text, encoding="utf-8")
    print(f"[platform] wrote {out_path} ({out_path.stat().st_size:,} bytes)")


def emit_forging_rs(vcad_dir: Path, out_path: Path) -> None:
    """Sync VcAD 04-1484 integral self-reinforced forged neck nozzle specs (NB/T 47008-2017)."""
    src = vcad_dir / "非标锻件库" / "通用" / "04-1484.json"
    if not src.exists():
        raise FileNotFoundError(f"Missing VcAD forging JSON: {src}")
    raw = json.loads(src.read_text(encoding="utf-8"))
    specs = raw if isinstance(raw, list) else raw.get("specs", [])
    lines = [
        "//! Auto-generated by `scripts/sync_vcad_standards.py` from `非标锻件库/通用/04-1484.json`.",
        "//!",
        "//! Reference: NB/T 47008-2017 / 工程图 04-1484 整体补强锻件接管（阶梯锥形长颈锻件）。",
        "",
        "#![allow(dead_code)]",
        "",
        "pub const FORGING_STD_CODE: &str = \"NB/T 47008-2017 (04-1484)\";",
        "",
        "#[derive(Debug, Clone, Copy)]",
        "pub struct ForgedNozzleSpec {",
        "    pub dn_mm: u16,",
        "    pub rating_class: u16,",
        "    pub small_end_od_mm: f64,",
        "    pub large_end_od_mm: f64,",
        "    pub inner_diameter_mm: f64,",
        "    pub total_height_mm: f64,",
        "    pub small_end_height_mm: f64,",
        "    pub taper_angle_deg: f64,",
        "    pub fillet_r_mm: f64,",
        "    pub is_exact_table: bool,",
        "}",
        "",
        "pub static VCAD_FORGED_NOZZLES: &[ForgedNozzleSpec] = &[",
    ]
    for sp in specs:
        d = sp.get("dimensions", sp)
        dn_raw = sp.get("公称直径DN", sp.get("dn", 100))
        dn_val = int(round(float(str(dn_raw).upper().replace("DN", "").strip())))
        cls_raw = sp.get("公称压力CLASS", sp.get("pressure_class", 300))
        cls_val = int(round(float(str(cls_raw).upper().replace("CLASS", "").strip())))
        small_od = float(d.get("小端外径", d.get("small_end_od", 114.3)))
        large_od = float(d.get("大端外径", d.get("large_end_od", 181.5)))
        inner_d = float(d.get("inner_diameter", d.get("内径", 101.5)))
        h_total = float(d.get("H_total", d.get("总高", 300.0)))
        small_h = float(d.get("小端高度", d.get("small_end_height", 20.0)))
        taper = float(d.get("锥段角度", d.get("taper_angle", 45.0)))
        fillet_r = float(d.get("圆角半径", d.get("fillet_r", 5.0)))
        lines.append(
            f"    ForgedNozzleSpec {{ dn_mm: {dn_val}, rating_class: {cls_val}, "
            f"small_end_od_mm: {small_od:.1f}, "
            f"large_end_od_mm: {large_od:.1f}, "
            f"inner_diameter_mm: {inner_d:.1f}, "
            f"total_height_mm: {h_total:.1f}, "
            f"small_end_height_mm: {small_h:.1f}, "
            f"taper_angle_deg: {taper:.1f}, "
            f"fillet_r_mm: {fillet_r:.1f}, "
            f"is_exact_table: true }},"
        )
    lines.extend([
        "];",
        "",
        "/// 优先精确命中 VcAD 04-1484 表；其它口径按 NB/T 47008-2017 / GB/T 150.3-2024 整体补强锻件比例派生。",
        "pub fn lookup_or_derive(dn_mm: f64, pipe_od_mm: f64, pipe_wall_mm: f64, total_h_mm: f64) -> ForgedNozzleSpec {",
        "    let dn_u = dn_mm.round().clamp(15.0, 2000.0) as u16;",
        "    if let Some(hit) = VCAD_FORGED_NOZZLES.iter().find(|r| r.dn_mm == dn_u) {",
        "        let mut out = *hit;",
        "        if total_h_mm > 60.0 {",
        "            out.total_height_mm = total_h_mm;",
        "        }",
        "        return out;",
        "    }",
        "    let id = (pipe_od_mm - 2.0 * pipe_wall_mm).max(pipe_od_mm * 0.65);",
        "    let extra_wall = (pipe_wall_mm * 2.2).clamp(24.0, 68.0);",
        "    let large_od = (pipe_od_mm + 2.0 * extra_wall).round();",
        "    ForgedNozzleSpec {",
        "        dn_mm: dn_u,",
        "        rating_class: 300,",
        "        small_end_od_mm: pipe_od_mm,",
        "        large_end_od_mm: large_od,",
        "        inner_diameter_mm: id,",
        "        total_height_mm: total_h_mm.max(180.0),",
        "        small_end_height_mm: 20.0,",
        "        taper_angle_deg: 45.0,",
        "        fillet_r_mm: 5.0,",
        "        is_exact_table: false,",
        "    }",
        "}",
        "",
    ])
    out_path.write_text("\n".join(lines), encoding="utf-8")
    print(f"[forging] wrote {out_path} ({len(specs)} exact records)")


def emit_saddle_rs(vcad_root: Path, out_path: Path) -> None:
    """Sync VcAD NB/T 47065.1-2018 87 saddle records (bolt_spec, allowable_load_kn, handbook_weight_kg)."""
    import re

    src = vcad_root / "crates" / "vessel-standards" / "src" / "saddle" / "tables.rs"
    if not src.exists():
        raise FileNotFoundError(f"Missing VcAD saddle tables.rs: {src}")
    text = src.read_text(encoding="utf-8")
    pattern = re.compile(
        r's_rec\(\s*"([^"]+)"\s*,\s*SaddleType::(A|BI|BII)\s*,\s*([0-9.]+)\s*,\s*(\d+)\s*,'
        r'(?:[^,]+,){6}\s*"([^"]+)"\s*,'
        r'(?:[^,]+,){5}\s*([0-9.]+)\s*,\s*([0-9.]+)\s*,?\s*\)'
    )
    rows = []
    for m in pattern.finditer(text):
        model_key = m.group(1)
        stype = m.group(2)
        dn = int(m.group(4))
        bolt_spec = m.group(5)
        load_kn = float(m.group(6))
        weight_kg = float(m.group(7))
        stype_code = {"A": 0, "BI": 1, "BII": 2}[stype]
        rows.append((stype_code, dn, model_key, bolt_spec, load_kn, weight_kg))
    rows.sort(key=lambda r: (r[0], r[1]))
    if not rows:
        raise RuntimeError(f"Parsed 0 saddle records from {src}")

    lines = [
        "//! Auto-generated by `scripts/sync_vcad_standards.py` from VcAD `saddle/tables.rs`.",
        "//!",
        "//! Source: NB/T 47065.1-2018 卧式容器鞍式支座（87 条官方型号的螺栓规格、允许载荷 Q 与图集单重）。",
        "",
        "#![allow(dead_code)]",
        "",
        "pub const SADDLE_TYPE_A: u8 = 0;",
        "pub const SADDLE_TYPE_BI: u8 = 1;",
        "pub const SADDLE_TYPE_BII: u8 = 2;",
        "",
        "#[derive(Debug, Clone, Copy)]",
        "pub struct VcadSaddleLoadRec {",
        "    pub stype: u8,",
        "    pub dn_mm: u16,",
        "    pub model_key: &'static str,",
        "    pub bolt_spec: &'static str,",
        "    pub allowable_load_kn: f64,",
        "    pub handbook_weight_kg: f64,",
        "}",
        "",
        f"pub const VCAD_SADDLE_COUNT: usize = {len(rows)};",
        "",
        "pub static VCAD_SADDLE_LOADS: &[VcadSaddleLoadRec] = &[",
    ]
    for stype_code, dn, model_key, bolt_spec, load_kn, weight_kg in rows:
        lines.append(
            f"    VcadSaddleLoadRec {{ stype: {stype_code}, dn_mm: {dn}, "
            f"model_key: \"{model_key}\", bolt_spec: \"{bolt_spec}\", "
            f"allowable_load_kn: {load_kn:.1f}, handbook_weight_kg: {weight_kg:.1f} }},"
        )
    lines.extend([
        "];",
        "",
        "/// 按鞍座型式（A/BI/BII）与容器内径 Di 查找 NB/T 47065.1-2018 最近标准型号的允许载荷与地脚螺栓规格。",
        "/// BIII/BIV/BV 为 DN168~950 的弯制/无垫板重型鞍座，本载荷表未收录其允许载荷，返回 None（不得误映射到 BII）。",
        "pub fn lookup_saddle_load(saddle_type: &str, di_mm: f64) -> Option<&'static VcadSaddleLoadRec> {",
        "    let u = saddle_type.trim().to_ascii_uppercase();",
        "    let stype = match u.as_str() {",
        "        \"A\" => SADDLE_TYPE_A,",
        "        \"BI\" => SADDLE_TYPE_BI,",
        "        \"BII\" => SADDLE_TYPE_BII,",
        "        _ => return None,",
        "    };",
        "    let best = VCAD_SADDLE_LOADS",
        "        .iter()",
        "        .filter(|r| r.stype == stype)",
        "        .min_by(|a, b| {",
        "            (a.dn_mm as f64 - di_mm)",
        "                .abs()",
        "                .total_cmp(&(b.dn_mm as f64 - di_mm).abs())",
        "        })?;",
        "    let tol = if best.dn_mm <= 1000 { 50.0 } else { 60.0 };",
        "    if (best.dn_mm as f64 - di_mm).abs() <= tol {",
        "        Some(best)",
        "    } else {",
        "        None",
        "    }",
        "}",
        "",
    ])
    out_path.write_text("\n".join(lines), encoding="utf-8")
    print(f"[saddle] wrote {out_path} ({len(rows)} official NB/T 47065.1-2018 records)")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--vcad-dir",
        type=Path,
        default=DEFAULT_VCAD_DIR,
        help="Path to vesselcad-rs/assets/standards directory",
    )
    args = parser.parse_args()
    rows = build_flange_table(args.vcad_dir)
    data_dir = SRC_DIR / "standards" / "data"
    emit_flange_rs(rows, data_dir / "vcad_flange_data.rs")
    emit_platform_rs(args.vcad_dir, data_dir / "vcad_platform_data.rs")
    emit_forging_rs(args.vcad_dir, data_dir / "vcad_forging_data.rs")
    emit_saddle_rs(args.vcad_dir.parent.parent, data_dir / "vcad_saddle_data.rs")
    return 0


if __name__ == "__main__":
    sys.exit(main())
