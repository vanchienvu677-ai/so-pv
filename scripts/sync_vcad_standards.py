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
    pub handrail_height_mm: f64,
}}

#[derive(Debug, Clone, Copy)]
pub struct SeiCageDims {{
    pub hoop_height_mm: f64,
    pub hoop_thick_mm: f64,
    pub rod_length_mm: f64,
    pub rod_thick_mm: f64,
    pub width_mm: f64,
    pub depth_mm: f64,
    pub hoop_spacing_mm: f64,
    pub rod_spacing_mm: f64,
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
    pub rail_height_mm: f64,
    pub post_spacing_mm: f64,
    pub rail_tube_diameter_mm: f64,
    pub rail_tube_wall_mm: f64,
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
}};

pub const SEI_CAGE: SeiCageDims = SeiCageDims {{
    hoop_height_mm: {f64(cage["hoopHeight"])},
    hoop_thick_mm: {f64(cage["hoopThick"])},
    rod_length_mm: {f64(cage["rodLength"])},
    rod_thick_mm: {f64(cage["rodThick"])},
    width_mm: {f64(cage["width"])},
    depth_mm: {f64(cage["depth"])},
    hoop_spacing_mm: {f64(cage["hoopSpacing"])},
    rod_spacing_mm: {f64(cage["rodSpacing"])},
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
    emit_flange_rs(rows, SRC_DIR / "vcad_flange_data.rs")
    emit_platform_rs(args.vcad_dir, SRC_DIR / "vcad_platform_data.rs")
    return 0


if __name__ == "__main__":
    sys.exit(main())
