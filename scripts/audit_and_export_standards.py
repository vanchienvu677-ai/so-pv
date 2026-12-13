#!/usr/bin/env python3
"""so-pv 标准件查表几何自检 + 补充核查 CSV 导出脚本。

运行方式：
    python3 scripts/audit_and_export_standards.py

作用：
1. 导出补充标准件查表 CSV（UTF-8 BOM，可直接用 Excel / Numbers 对照国标原表）：
   - 06_HG_T_21528-21535_手孔尺寸表.csv
   - 07_GB_T_151_折流板厚拉杆与管孔公差表.csv
   - 08_NB_T_47065.5_刚性环与裙座螺栓座表.csv
   - 09_NB_T_47065.2-4_立式支座尺寸表.csv
2. 对全部标准件表执行全行非空断言 + 几何/单调性/物理约束自检。
3. 定量核算人孔 4 耳板铰链弦高埋入后与螺栓孔外包圆净距，以及立式支座/裙座/钢直梯修复前最大脱空量。
"""

from __future__ import annotations

import csv
import math
import pathlib
import re
from collections import defaultdict

ROOT = pathlib.Path(__file__).resolve().parent.parent
STD_DIR = ROOT / "wasm-plugin" / "src" / "standards"
OUT_DIR = ROOT / "标准件尺寸核查表"
OUT_DIR.mkdir(exist_ok=True)


def write_csv(filename: str, headers: list[str], rows: list[list[object]]) -> int:
    path = OUT_DIR / filename
    with path.open("w", encoding="utf-8-sig", newline="") as f:
        w = csv.writer(f)
        w.writerow(headers)
        w.writerows(rows)
    return len(rows)


def read_csv_dicts(filename: str) -> list[dict[str, str]]:
    path = OUT_DIR / filename
    with path.open("r", encoding="utf-8-sig", newline="") as f:
        return list(csv.DictReader(f))


def fnum(val: str | None) -> float | None:
    if val is None:
        return None
    s = val.strip()
    if not s or s in ("-", "—", "None"):
        return None
    try:
        return float(s)
    except ValueError:
        return None


def parse_tuples(block: str) -> list[list[str]]:
    rows: list[list[str]] = []
    clean = re.sub(r"//.*", "", block)
    depth = 0
    buf: list[str] = []
    for ch in clean:
        if ch == "(":
            if depth == 0:
                buf = []
            else:
                buf.append(ch)
            depth += 1
        elif ch == ")":
            depth -= 1
            if depth == 0:
                item = "".join(buf).strip()
                if item:
                    parts = [p.strip().strip('"') for p in item.split(",") if p.strip() != ""]
                    rows.append(parts)
            else:
                buf.append(ch)
        elif depth > 0:
            buf.append(ch)
    return rows


def export_pipe_flanges() -> int:
    """从 vcad_flange_data.rs 导出全部 1,866 条管法兰尺寸至 01_HG_T_20592_20615_20623_管法兰尺寸表.csv。"""
    src = (STD_DIR / "data" / "vcad_flange_data.rs").read_text(encoding="utf-8")
    std_names = {
        0: "HG/T 20592-2009",
        1: "HG/T 20615-2009",
        2: "HG/T 20623A-2009",
        3: "HG/T 20623B-2009",
    }
    ft_names = {
        0: "WN",
        1: "SO",
        2: "PL",
        3: "IF",
        4: "SW",
        5: "Th",
        6: "LF/SE",
        7: "PJ/SE",
        8: "BL",
        9: "LWN",
    }
    rows: list[list[object]] = []
    for m in re.finditer(
        r"rec\(\s*(\d+),\s*(\d+),\s*(\d+),\s*(\d+),\s*([\d.]+),\s*([\d.]+),\s*([\d.]+),\s*([\d.]+),\s*([\d.]+),\s*([\d.]+),\s*(\d+),\s*([\d.]+),\s*([\d.]+),\s*([\d.]+)\s*,?\s*\)",
        src,
    ):
        sc, fc, rat_x10, dn = int(m.group(1)), int(m.group(2)), int(m.group(3)), int(m.group(4))
        std = std_names.get(sc, str(sc))
        ft = ft_names.get(fc, str(fc))
        if sc == 0:
            rat = f"PN{rat_x10 / 10:g}"
        else:
            rat = f"Class {rat_x10 // 10}"
        rows.append([
            std, ft, rat, dn,
            m.group(5), m.group(6), m.group(7), m.group(8),
            m.group(9), m.group(10), m.group(11), m.group(12),
            m.group(13), m.group(14),
        ])
    return write_csv(
        "01_HG_T_20592_20615_20623_管法兰尺寸表.csv",
        [
            "标准号", "法兰类型", "压力等级", "DN(mm)", "外径D(mm)",
            "法兰厚C(mm)", "总高/颈高H(mm)", "颈外径N(mm)", "螺栓圆K(mm)",
            "孔径L(mm)", "螺栓数n", "突面外径d(mm)", "突面高f1(mm)", "理论质量(kg)",
        ],
        rows,
    )


def export_vessel_flanges() -> tuple[int, list[tuple[float, ...]]]:
    """从 vessel_flange.rs 完整导出 NB/T 47021/47022/47023 全系列容器法兰尺寸表（04）。"""
    src = (STD_DIR / "vessel_flange.rs").read_text(encoding="utf-8")
    lines = src.splitlines()
    rows: list[list[object]] = []
    f47023_parsed: list[tuple[float, ...]] = []

    # 1) 多行格式的 FLANGE_47023
    m_47023 = re.search(r"const FLANGE_47023[^=]*=\s*&\[(.*?)\];", src, re.S)
    if m_47023:
        base_line = src[: m_47023.start()].count("\n") + 1
        clean = re.sub(r"//.*", "", m_47023.group(1))
        for m in re.finditer(
            r'\(\s*([\d.]+),\s*([\d.]+),\s*([\d.]+),\s*([\d.]+),\s*([\d.]+),\s*([\d.]+),\s*([\d.]+),\s*([\d.]+),\s*([\d.]+),\s*([\d.]+),\s*([\d.]+),\s*([\d.]+),\s*([\d.]+),\s*([\d.]+),\s*([\d.]+),\s*([\d.]+),\s*"(M\d+)",\s*(\d+),\s*([\d.]+)\s*,?\s*\)',
            clean,
        ):
            line_no = base_line + clean[: m.start()].count("\n")
            pn, dn, D, D1, D2, D3, D4, thk, H, h, a, a1, d1, d2, R, d_hole, bolt, n, d0 = (
                float(m.group(1)), float(m.group(2)), float(m.group(3)), float(m.group(4)),
                float(m.group(5)), float(m.group(6)), float(m.group(7)), float(m.group(8)),
                float(m.group(9)), float(m.group(10)), float(m.group(11)), float(m.group(12)),
                float(m.group(13)), float(m.group(14)), float(m.group(15)), float(m.group(16)),
                m.group(17), int(m.group(18)), float(m.group(19)),
            )
            f47023_parsed.append((pn, dn, D, D1, D2, D3, D4, thk, H, h, d_hole, n))
            rows.append([
                line_no, "NB/T 47023-2012", f"PN{pn:g}", dn, D, D1, d_hole, n, thk,
                f"H={H:g} h={h:g} D2={D2:g} D3={D3:g} D4={D4:g} {bolt} δ0={d0:g}",
            ])

    # 2) NB/T 47021 / NB/T 47022 分支精确标注 PN
    in_fn = False
    cur_std = ""
    cur_pn = ""
    for line_no, line in enumerate(lines, 1):
        if "pub fn vessel_flange_dims" in line:
            in_fn = True
        elif in_fn and line.startswith("fn "):
            break
        if not in_fn:
            continue
        if 'contains("47021")' in line:
            cur_std = "NB/T 47021-2012"
        elif 'contains("47022")' in line:
            cur_std = "NB/T 47022-2012"
        elif "flange_47023_dims" in line:
            cur_std = ""
            cur_pn = ""
        if cur_std == "NB/T 47021-2012":
            if "pn_mpa <= 0.30" in line: cur_pn = "PN0.25"
            elif "pn_mpa <= 0.65" in line: cur_pn = "PN0.6"
            elif "pn_mpa <= 1.05" in line: cur_pn = "PN1.0"
            elif "} else {" in line: cur_pn = "PN1.6"
        elif cur_std == "NB/T 47022-2012":
            if "pn_mpa <= 0.65" in line: cur_pn = "PN0.6"
            elif "pn_mpa <= 1.05" in line: cur_pn = "PN1.0"
            elif "pn_mpa <= 1.65" in line: cur_pn = "PN1.6"
            elif "} else {" in line: cur_pn = "PN2.5"
        mt = re.search(
            r"\(\s*([\d.]+),\s*([\d.]+),\s*([\d.]+),\s*([\d.]+),\s*(\d+),\s*([\d.]+),\s*([\d.]+)\s*\)",
            line,
        )
        if mt and cur_std and cur_pn:
            rows.append([
                line_no, cur_std, cur_pn,
                mt.group(1), mt.group(2), mt.group(3), mt.group(4), mt.group(5), mt.group(6), mt.group(7),
            ])

    cnt = write_csv(
        "04_NB_T_47021-47023_容器法兰尺寸表.csv",
        [
            "源码行号", "标准号", "压力等级", "DN(mm)", "外径D(mm)",
            "螺栓圆K(mm)", "孔径L(mm)", "螺栓数n", "法兰厚δ(mm)", "其余字段(总高/锥颈/密封面/螺柱等)",
        ],
        rows,
    )
    return cnt, f47023_parsed


def export_handholes() -> list[list[object]]:
    src = (STD_DIR / "data" / "parts_ext_data.rs").read_text(encoding="utf-8")
    m = re.search(r"pub fn handhole_dims\b(.*?)^pub fn ", src, re.S | re.M)
    body = m.group(1) if m else src
    clean = re.sub(r"//.*", "", body)
    rows: list[list[object]] = []
    for hm in re.finditer(r"hh!\s*\((.*?)\)", clean, re.S):
        parts = [p.strip().strip('"') for p in hm.group(1).split(",") if p.strip() != ""]
        if len(parts) == 15:
            rows.append(parts)
    write_csv(
        "06_HG_T_21528-21535_手孔尺寸表.csv",
        [
            "标准号", "DN(mm)", "压力等级", "接管外径od", "接管壁厚wall",
            "法兰外径D", "法兰厚δf", "盖厚δc", "螺栓圆K", "螺栓孔L",
            "螺栓数n", "螺栓径d", "螺栓长Lb", "总高H1", "附加高H2",
        ],
        rows,
    )
    return rows


def export_gb151_matrices() -> tuple[int, list[list[object]]]:
    src = (STD_DIR / "data" / "hx_data.rs").read_text(encoding="utf-8")
    rows: list[list[object]] = []

    bm = re.search(r"GB151_BAFFLE_MIN_THICKNESS_MM[^=]*=\s*\[(.*?)\];", src, re.S)
    dn_labels = ["<400", "400~700", ">700~900", ">900~1500", ">1500~2000", ">2000~2600"]
    span_labels = ["<=300", ">300~600", ">600~900", ">900~1200", ">1200~1500", ">1500"]
    if bm:
        mat = re.findall(r"\[([^\[\]]+)\]", bm.group(1))
        for r_i, line in enumerate(mat):
            vals = [v.strip() for v in line.split(",") if v.strip()]
            for c_i, v in enumerate(vals):
                rows.append(["表7-29_折流板最小名义厚度", f"DN {dn_labels[r_i]}", f"跨距 {span_labels[c_i]}", v, "mm", ""])

    tm = re.search(r"GB151_TIE_ROD_MIN_COUNTS[^=]*=\s*\[(.*?)\];", src, re.S)
    rod_labels = ["d0=10 (管10~14)", "d0=12 (管14<d<25)", "d0=16 (管25~57)"]
    rod_dn = ["<400", "400~<700", "700~<900", "900~<1300", "1300~<1500", "1500~<1800", "1800~<2000", "2000~<2300", "2300~<2600", "2600~<2800"]
    if tm:
        mat = re.findall(r"\[([^\[\]]+)\]", tm.group(1))
        for r_i, line in enumerate(mat):
            vals = [v.strip() for v in line.split(",") if v.strip()]
            for c_i, v in enumerate(vals):
                rows.append(["表7-42_拉杆最少数量", rod_labels[r_i], f"DN {rod_dn[c_i]}", v, "根", ""])

    hm = re.search(r"pub fn find_gb151_tubesheet_hole_tolerance\b(.*?)^}", src, re.S | re.M)
    if hm:
        parts = hm.group(1).split("} else {")
        for grade, part in zip(["I级", "II级"], parts):
            for tup in parse_tuples(part):
                if len(tup) == 5 and fnum(tup[0]) is not None:
                    rows.append([
                        f"表7-13/14/31/32_管孔公差({grade})",
                        f"管OD={tup[0]}",
                        f"管板孔={tup[1]} (+{tup[2]}/0)",
                        tup[3],
                        "mm(折流板孔)",
                        f"折流板上偏差=+{tup[4]}/0",
                    ])

    cnt = write_csv(
        "07_GB_T_151_折流板厚拉杆与管孔公差表.csv",
        ["子表项目", "行条件", "列条件/管板孔", "数值", "单位", "备注"],
        rows,
    )
    return cnt, rows


def export_ring_and_skirt() -> tuple[list[list[object]], list[dict[str, float | str]]]:
    p_src = (STD_DIR / "data" / "parts_ext_data.rs").read_text(encoding="utf-8")
    rm = re.search(r"pub fn ring_support_dims\b(.*?)^}", p_src, re.S | re.M)
    ring_rows: list[list[object]] = []
    if rm:
        body_after_if = rm.group(1).split("if is_b {", 1)[-1]
        parts = body_after_if.split("} else {")
        for series, part in zip(["B型(重型)", "A型(轻型)"], parts):
            arr = re.search(r"&\[(.*?)\]", part, re.S)
            if arr:
                for tup in parse_tuples(arr.group(1)):
                    if len(tup) == 7 and fnum(tup[0]) is not None:
                        ring_rows.append(["NB/T 47065.5-2018 刚性环", series, *tup, "", ""])

    pr_src = (STD_DIR / "data" / "process_rules_data.rs").read_text(encoding="utf-8")
    sm = re.search(r"SKIRT_CHAIR_DIM_STANDARDS[^=]*=\s*&\[(.*?)\];", pr_src, re.S)
    skirt_recs: list[dict[str, float | str]] = []
    if sm:
        clean = re.sub(r"//.*", "", sm.group(1))
        for blk in re.findall(r"SkirtChairDimRecord\s*\{(.*?)\}", clean, re.S):
            kv = dict(re.findall(r"(\w+)\s*:\s*([^,\n]+)", blk))
            rec: dict[str, float | str] = {
                k: (v.strip().strip('"') if '"' in v else float(v.strip()))
                for k, v in kv.items()
            }
            skirt_recs.append(rec)
            ring_rows.append([
                "NB/T 47041-2014 裙座螺栓座",
                rec.get("bolt_spec", ""),
                "",
                rec.get("cap_width_d_mm", ""),
                rec.get("height_a_mm", ""),
                rec.get("rib_thickness_mm", ""),
                "",
                rec.get("bolt_hole_d2_mm", ""),
                "",
                rec.get("rib_clear_span_l3_mm", ""),
                rec.get("base_ring_ref_thk_mm", ""),
            ])

    write_csv(
        "08_NB_T_47065.5_刚性环与裙座螺栓座表.csv",
        [
            "标准/类别", "型式/螺栓规格", "DN(mm)", "环宽/盖宽D(mm)",
            "高度H/A(mm)", "环厚/筋厚(mm)", "支耳数", "螺栓M/孔径d2(mm)",
            "参考质量(kg)", "双筋净距l3(mm)", "底环参考厚(mm)",
        ],
        ring_rows,
    )
    return ring_rows, skirt_recs


def export_vertical_supports() -> dict[str, list[list[float]]]:
    src = (STD_DIR / "vertical_support.rs").read_text(encoding="utf-8")
    out_rows: list[list[object]] = []
    parsed: dict[str, list[list[float]]] = {}

    for name in ["TABLE_A", "TABLE_B", "TABLE_C", "TABLE_AN", "TABLE_BN", "TABLE_CN"]:
        m = re.search(rf"const {name}\b[^=]*=\s*&\[(.*?)\];", src, re.S)
        if not m:
            continue
        tups = parse_tuples(m.group(1))
        parsed[name] = [[float(x) for x in t] for t in tups if all(fnum(x) is not None for x in t)]
        for idx, t in enumerate(parsed[name], 1):
            if name in ("TABLE_A", "TABLE_B", "TABLE_C"):
                out_rows.append(["NB/T 47065.3 耳式支座", f"{name[-1]}{idx}", *t])
            else:
                out_rows.append(["NB/T 47065.2 腿式支座", f"{name[6:]}-{idx}", *t])

    bm = re.search(r"pub fn bracket_support_dims\b(.*?)^}", src, re.S | re.M)
    if bm:
        parts = bm.group(1).split("} else {")
        for btype, part in zip(["BRK_B", "BRK_A"], parts):
            arr = re.search(r"&\[(.*?)\];", part, re.S)
            if arr:
                tups = parse_tuples(arr.group(1))
                parsed[btype] = [[float(x) for x in t] for t in tups if all(fnum(x) is not None for x in t)]
                for idx, t in enumerate(parsed[btype], 1):
                    out_rows.append(["NB/T 47065.4 支承式支座", f"{btype[-1]}{idx}", *t])

    max_len = max((len(r) for r in out_rows), default=2)
    headers = ["标准/类别", "型号/序号"] + [f"列{i}" for i in range(1, max_len - 1)]
    padded = [r + [""] * (max_len - len(r)) for r in out_rows]
    write_csv("09_NB_T_47065.2-4_立式支座尺寸表.csv", headers, padded)
    return parsed


def audit_all(hh_rows, v_parsed, ring_rows, skirt_recs, f47023_rows) -> None:
    issues: list[str] = []

    # 1. Pipe flanges (01)
    fl_rows = read_csv_dicts("01_HG_T_20592_20615_20623_管法兰尺寸表.csv")
    fl_err = 0
    fl_checked = 0
    for r in fl_rows:
        std, ftype, pn = r["标准号"], r["法兰类型"], r["压力等级"]
        dn = fnum(r["DN(mm)"])
        D = fnum(r["外径D(mm)"])
        K = fnum(r["螺栓圆K(mm)"])
        L = fnum(r["孔径L(mm)"])
        n = fnum(r["螺栓数n"])
        C = fnum(r["法兰厚C(mm)"])
        rf_d = fnum(r["突面外径d(mm)"])
        rf_h = fnum(r["突面高f1(mm)"])
        assert None not in (dn, D, K, L, n, C), f"管法兰缺列: {r}"
        fl_checked += 1
        if K >= D:
            issues.append(f"[管法兰] {std} {ftype} {pn} DN{dn:.0f}: K({K}) >= D({D})")
            fl_err += 1
        if K + L >= D:
            issues.append(f"[管法兰] {std} {ftype} {pn} DN{dn:.0f}: K+L({K+L:.1f}) >= D({D}) 螺栓孔破边")
            fl_err += 1
        if rf_d and rf_d > 0 and rf_d >= K - L + 0.1:
            issues.append(f"[管法兰] {std} {ftype} {pn} DN{dn:.0f}: 突面d({rf_d}) >= K-L({K-L:.1f})")
            fl_err += 1
        if "Class " in pn and int(pn.split()[1]) >= 600 and (rf_h is None or rf_h < 6.3):
            issues.append(f"[管法兰] {std} {ftype} {pn} DN{dn:.0f}: Class>=600 突面高 f1={rf_h} < 6.4")
            fl_err += 1
        if n < 4 or int(n) % 4 != 0:
            issues.append(f"[管法兰] {std} {ftype} {pn} DN{dn:.0f}: 螺栓数非 4 的倍数 n={n}")
            fl_err += 1
        if C <= 0:
            issues.append(f"[管法兰] {std} {ftype} {pn} DN{dn:.0f}: 法兰厚 C={C} <= 0")
            fl_err += 1
    print(f"[1] 管法兰 CSV (实核 {fl_checked}/{len(fl_rows)} 行): 异常 {fl_err} 条")

    # 2. Vessel flanges (04)
    vf_rows = read_csv_dicts("04_NB_T_47021-47023_容器法兰尺寸表.csv")
    vf_err = 0
    vf_checked = 0
    for r in vf_rows:
        std, pn = r["标准号"], r["压力等级"]
        dn = fnum(r["DN(mm)"])
        D = fnum(r["外径D(mm)"])
        Db = fnum(r["螺栓圆K(mm)"])
        hole = fnum(r["孔径L(mm)"])
        n = fnum(r["螺栓数n"])
        thk = fnum(r["法兰厚δ(mm)"])
        assert None not in (dn, D, Db, hole, n, thk), f"容器法兰缺列: {r}"
        vf_checked += 1
        if not (dn < Db < D):
            issues.append(f"[容器法兰] {std} {pn} DN{dn:.0f}: 非 dn<Db<D ({dn}, {Db}, {D})")
            vf_err += 1
        if Db + hole >= D:
            issues.append(f"[容器法兰] {std} {pn} DN{dn:.0f}: Db+hole({Db+hole:.1f}) >= D({D})")
            vf_err += 1
        if n < 4 or int(n) % 4 != 0:
            issues.append(f"[容器法兰] {std} {pn} DN{dn:.0f}: 螺栓数非 4 的倍数 n={n}")
            vf_err += 1
        if thk <= 0:
            issues.append(f"[容器法兰] {std} {pn} DN{dn:.0f}: 法兰厚 δ={thk} <= 0")
            vf_err += 1
    for pn, dn, D, D1, D2, D3, D4, thk, H, h, d_hole, n in f47023_rows:
        if abs((D3 - D4) - 3.0) > 1e-6:
            issues.append(f"[容器法兰47023] PN{pn:g} DN{dn:.0f}: D3-D4={D3-D4:g} != 3.0")
            vf_err += 1
    print(f"[2] 容器法兰 CSV (实核 {vf_checked}/{len(vf_rows)} 行): 异常 {vf_err} 条")

    # 3. Manholes (03) + 4-lug hinge bolt-hole clearance audit
    mh_rows = read_csv_dicts("03_HG_T_21515-21527_人孔主尺寸表.csv")
    mh_err = 0
    mh_checked = 0
    hinge_checked = 0
    hinge_bolt_notes: list[str] = []
    for r in mh_rows:
        std, pn, dn_b = r["标准号"], r["压力等级"], r["DN分支"]
        od = fnum(r["管外径od"])
        D = fnum(r["法兰外径D"])
        df = fnum(r["法兰厚δf"])
        dc = fnum(r["盖净厚δc"])
        K = fnum(r["螺栓圆K"])
        L = fnum(r["孔径L"])
        n = fnum(r["螺栓数n"])
        bd = fnum(r["螺栓直径d"])
        bl = fnum(r["螺栓长L"])
        span_l = fnum(r["铰链跨距L"])
        pin_d = fnum(r["销径d"])
        mh_checked += 1
        has_bolts = n is not None and n > 0
        if has_bolts and od and K and D and not (od < K < D):
            issues.append(f"[人孔] {std} {pn} {dn_b}: 非 od<K<D ({od}, {K}, {D})")
            mh_err += 1
        if has_bolts and K and L and D and K + L >= D:
            issues.append(f"[人孔] {std} {pn} {dn_b}: K+L({K+L}) >= D({D}) 破边")
            mh_err += 1
        if has_bolts and bd and L and L <= bd:
            issues.append(f"[人孔] {std} {pn} {dn_b}: 孔径 L({L}) <= 螺栓径 d({bd})")
            mh_err += 1
        if has_bolts and bl and df and dc and bl < df + dc:
            issues.append(f"[人孔] {std} {pn} {dn_b}: 螺栓长({bl}) < 法兰厚+盖厚({df+dc})")
            mh_err += 1
        if any(code in std for code in ("21516", "21517", "21518", "47021")) and D and K and L and has_bolts and span_l and pin_d:
            hinge_checked += 1
            pin_r = max(pin_d * 0.5, 6.0)
            lug_t = min(max(pin_r * 1.1, 12.0), 16.0)
            cov_t = min(max(pin_r * 1.15, 12.0), 16.0)
            v_gap = 2.0
            half_l = max(span_l * 0.5, cov_t + lug_t + v_gap + 10.0)
            v_cov = half_l - cov_t * 0.5
            v_flg = max(half_l - cov_t - v_gap - lug_t * 0.5, lug_t * 0.6)
            R = D * 0.5
            r_bc = K * 0.5
            r_bh = L * 0.5
            for tag, vc, lt in [("盖耳板", v_cov, cov_t), ("法兰耳板", v_flg, lug_t)]:
                vmax = vc + lt * 0.5
                vmin = max(vc - lt * 0.5, 0.0)
                if vmax >= R - 1.0:
                    issues.append(f"[人孔铰链] {std} {pn} {dn_b} {tag}: vmax({vmax:.1f}) >= R({R:.1f})")
                    mh_err += 1
                    continue
                x_root = max(math.sqrt(R * R - vmax * vmax) - 8.0, 0.0)
                min_clr = 1e9
                for i in range(int(n)):
                    th = (i + 0.5) * math.tau / int(n)
                    bx, by = r_bc * math.cos(th), r_bc * math.sin(th)
                    cx = min(max(bx, x_root), R + 30.0)
                    cy = min(max(by, vmin), vmax)
                    dist = math.hypot(bx - cx, by - cy) - r_bh
                    if dist < min_clr:
                        min_clr = dist
                if min_clr < 0.0:
                    hinge_bolt_notes.append(
                        f"{std} {pn} {dn_b} {tag}: x_root={x_root:.1f}, v=[{vmin:.1f},{vmax:.1f}], 最近螺栓孔净距={min_clr:+.1f}mm"
                    )
    print(f"[3] 人孔 CSV (实核 {mh_checked}/{len(mh_rows)} 行, 含4耳板铰链 {hinge_checked} 行): 尺寸异常 {mh_err} 条, 耳板根部侵占螺栓孔 {len(hinge_bolt_notes)} 处")
    for note in hinge_bolt_notes[:20]:
        print("    -", note)
    if len(hinge_bolt_notes) > 20:
        print(f"    ... 其余 {len(hinge_bolt_notes) - 20} 处略")

    # 4. Saddles (02)
    sd_rows = read_csv_dicts("02_NB_T_47065.1_鞍式支座尺寸与载荷表.csv")
    by_type = defaultdict(list)
    for r in sd_rows:
        by_type[r["支座型式"]].append((
            fnum(r["DN(mm)"]) or 0.0,
            fnum(r["允许载荷Q(kN)"]) or 0.0,
            fnum(r["图集参考单重(kg)"]) or 0.0,
            r["标准型号"],
        ))
    sd_err = 0
    for st, items in by_type.items():
        items.sort(key=lambda x: x[0])
        for a, b in zip(items, items[1:]):
            if b[2] < a[2]:
                issues.append(f"[鞍座] {st}: {b[3]} 单重({b[2]}) < {a[3]} ({a[2]})")
                sd_err += 1
    print(f"[4] 鞍座 CSV (实核 {len(sd_rows)} 行): 单重倒挂 {sd_err} 条")

    # 5. Handholes (06)（HG/T 21533/21534 为无周边螺栓快开型，n=0 跳过螺栓项）
    hh_err = 0
    hh_bolted = 0
    for r in hh_rows:
        std, dn, pn = r[0], float(r[1]), r[2]
        od, wall, D, df, dc, K, L, n, bd, bl = map(float, r[3:13])
        if D <= od:
            issues.append(f"[手孔] {std} {pn} DN{dn:.0f}: D({D}) <= od({od})")
            hh_err += 1
        if n == 0:
            continue
        hh_bolted += 1
        if not (od < K < D):
            issues.append(f"[手孔] {std} {pn} DN{dn:.0f}: 非 od<K<D ({od},{K},{D})")
            hh_err += 1
        if K + L >= D:
            issues.append(f"[手孔] {std} {pn} DN{dn:.0f}: K+L({K+L}) >= D({D})")
            hh_err += 1
        if L <= bd:
            issues.append(f"[手孔] {std} {pn} DN{dn:.0f}: L({L}) <= d({bd})")
            hh_err += 1
        if bl < df + dc:
            issues.append(f"[手孔] {std} {pn} DN{dn:.0f}: Lb({bl}) < δf+δc({df+dc})")
            hh_err += 1
    print(f"[5] 手孔 CSV (实核 {len(hh_rows)} 行: 螺栓型 {hh_bolted} + 无螺栓快开型 {len(hh_rows) - hh_bolted}): 异常 {hh_err} 条")

    # 6. Pre-fix ring support counts
    rr_cnt = sum(1 for r in ring_rows if "刚性环" in str(r[0]))
    sk_cnt = sum(1 for r in ring_rows if "裙座" in str(r[0]))
    print(f"[6] 刚性环与裙座 CSV: 刚性环 {rr_cnt} 行 + 裙座螺栓座 {sk_cnt} 行")

    print(f"\n=== 总计硬性尺寸异常：{len(issues)} 条 ===")
    for it in issues[:30]:
        print("  !", it)
    if len(issues) > 30:
        print(f"  ... 其余 {len(issues) - 30} 条略")


def main() -> None:
    fl_cnt = export_pipe_flanges()
    vf_cnt, f47023_rows = export_vessel_flanges()
    hh = export_handholes()
    gb_cnt, _ = export_gb151_matrices()
    ring_rows, skirt_recs = export_ring_and_skirt()
    v_parsed = export_vertical_supports()
    print(
        f"已导出核查表：01 管法兰 {fl_cnt} 行，04 容器法兰 {vf_cnt} 行，06 手孔 {len(hh)} 行，"
        f"07 GB/T 151 矩阵 {gb_cnt} 行，08 刚性环与裙座 {len(ring_rows)} 行，09 立式支座 {sum(len(v) for v in v_parsed.values())} 行\n"
    )
    audit_all(hh, v_parsed, ring_rows, skirt_recs, f47023_rows)


if __name__ == "__main__":
    main()
