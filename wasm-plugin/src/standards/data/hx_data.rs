//! GB/T 151-2026《热交换器》、GB/T 29465-2023 与 TEMA RCB-7.41 标准数据表。
//!
//! 单一真源对齐：`huyang-pv/crates/pv-standards/src/heat_exchanger_tables.rs`。
//! 覆盖：换热管中心距与 U 形管最小弯曲半径（Φ10~Φ57）、折流板最小厚度矩阵、
//! 拉杆直径与最少数量矩阵、I/II 级管板与折流板管孔公差、浮头外头盖侧法兰与 B 型勾圈、
//! TEMA RCB-7.41 管板管孔公差。

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct TubePitchStandardRecord {
    pub standard: &'static str,
    pub tube_od_mm: f64,
    pub min_pitch_mm: f64,
    pub partition_adjacent_pitch_mm: f64,
    pub u_bend_min_radius_mm: f64,
}

pub const GB151_TUBE_PITCH_STANDARDS: &[TubePitchStandardRecord] = &[
    TubePitchStandardRecord {
        standard: "GB/T 151-2026",
        tube_od_mm: 10.0,
        min_pitch_mm: 14.0,
        partition_adjacent_pitch_mm: 28.0,
        u_bend_min_radius_mm: 20.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2026",
        tube_od_mm: 12.0,
        min_pitch_mm: 16.0,
        partition_adjacent_pitch_mm: 30.0,
        u_bend_min_radius_mm: 24.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2026",
        tube_od_mm: 14.0,
        min_pitch_mm: 19.0,
        partition_adjacent_pitch_mm: 32.0,
        u_bend_min_radius_mm: 30.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2026",
        tube_od_mm: 16.0,
        min_pitch_mm: 22.0,
        partition_adjacent_pitch_mm: 35.0,
        u_bend_min_radius_mm: 32.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2026",
        tube_od_mm: 19.0,
        min_pitch_mm: 25.0,
        partition_adjacent_pitch_mm: 38.0,
        u_bend_min_radius_mm: 40.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2026",
        tube_od_mm: 20.0,
        min_pitch_mm: 26.0,
        partition_adjacent_pitch_mm: 40.0,
        u_bend_min_radius_mm: 40.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2026",
        tube_od_mm: 22.0,
        min_pitch_mm: 28.0,
        partition_adjacent_pitch_mm: 42.0,
        u_bend_min_radius_mm: 45.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2026",
        tube_od_mm: 25.0,
        min_pitch_mm: 32.0,
        partition_adjacent_pitch_mm: 44.0,
        u_bend_min_radius_mm: 50.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2026",
        tube_od_mm: 30.0,
        min_pitch_mm: 38.0,
        partition_adjacent_pitch_mm: 50.0,
        u_bend_min_radius_mm: 60.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2026",
        tube_od_mm: 32.0,
        min_pitch_mm: 40.0,
        partition_adjacent_pitch_mm: 52.0,
        u_bend_min_radius_mm: 65.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2026",
        tube_od_mm: 35.0,
        min_pitch_mm: 44.0,
        partition_adjacent_pitch_mm: 56.0,
        u_bend_min_radius_mm: 70.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2026",
        tube_od_mm: 38.0,
        min_pitch_mm: 48.0,
        partition_adjacent_pitch_mm: 60.0,
        u_bend_min_radius_mm: 76.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2026",
        tube_od_mm: 45.0,
        min_pitch_mm: 57.0,
        partition_adjacent_pitch_mm: 68.0,
        u_bend_min_radius_mm: 90.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2026",
        tube_od_mm: 50.0,
        min_pitch_mm: 64.0,
        partition_adjacent_pitch_mm: 76.0,
        u_bend_min_radius_mm: 100.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2026",
        tube_od_mm: 55.0,
        min_pitch_mm: 70.0,
        partition_adjacent_pitch_mm: 78.0,
        u_bend_min_radius_mm: 110.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2026",
        tube_od_mm: 57.0,
        min_pitch_mm: 72.0,
        partition_adjacent_pitch_mm: 80.0,
        u_bend_min_radius_mm: 115.0,
    },
];

pub fn find_gb151_tube_pitch(tube_od_mm: f64) -> Option<&'static TubePitchStandardRecord> {
    if !tube_od_mm.is_finite() || tube_od_mm <= 0.0 {
        return None;
    }
    GB151_TUBE_PITCH_STANDARDS
        .iter()
        .find(|r| (r.tube_od_mm - tube_od_mm).abs() <= 0.2)
}

/// GB/T 151-2026 表 7-29 折流板或支持板的最小名义厚度（mm）。
/// 行：DN `<400`, `400~700`, `>700~900`, `>900~1500`, `>1500~2000`, `>2000~2600`,
/// `>2600~3200`, `>3200~4000`, `>4000~5000`, `>5000~6000`；
/// 列：无支撑跨距 L `≤300`, `>300~600`, `>600~900`, `>900~1200`, `>1200~1500`, `>1500`。
/// 注：原表 DN>1500 且 L≤300 等标“—”的格按相邻较厚档下限保守取值。
pub const GB151_BAFFLE_MIN_THICKNESS_MM: [[f64; 6]; 10] = [
    [3.0, 4.0, 5.0, 8.0, 10.0, 10.0],
    [4.0, 5.0, 6.0, 10.0, 10.0, 12.0],
    [5.0, 6.0, 8.0, 10.0, 12.0, 16.0],
    [6.0, 8.0, 10.0, 12.0, 16.0, 16.0],
    [10.0, 10.0, 12.0, 16.0, 20.0, 20.0],
    [12.0, 12.0, 14.0, 18.0, 22.0, 24.0],
    [14.0, 14.0, 18.0, 22.0, 24.0, 24.0],
    [20.0, 20.0, 20.0, 24.0, 24.0, 24.0],
    [22.0, 22.0, 22.0, 24.0, 26.0, 26.0],
    [22.0, 22.0, 22.0, 24.0, 26.0, 28.0],
];

pub fn gb151_baffle_min_thickness_mm(shell_dn_mm: f64, unsupported_span_mm: f64) -> Option<f64> {
    if !shell_dn_mm.is_finite()
        || !unsupported_span_mm.is_finite()
        || shell_dn_mm <= 0.0
        || unsupported_span_mm <= 0.0
        || shell_dn_mm > 6000.0
    {
        return None;
    }
    let row = if shell_dn_mm < 400.0 {
        0
    } else if shell_dn_mm <= 700.0 {
        1
    } else if shell_dn_mm <= 900.0 {
        2
    } else if shell_dn_mm <= 1500.0 {
        3
    } else if shell_dn_mm <= 2000.0 {
        4
    } else if shell_dn_mm <= 2600.0 {
        5
    } else if shell_dn_mm <= 3200.0 {
        6
    } else if shell_dn_mm <= 4000.0 {
        7
    } else if shell_dn_mm <= 5000.0 {
        8
    } else {
        9
    };
    let col = if unsupported_span_mm <= 300.0 {
        0
    } else if unsupported_span_mm <= 600.0 {
        1
    } else if unsupported_span_mm <= 900.0 {
        2
    } else if unsupported_span_mm <= 1200.0 {
        3
    } else if unsupported_span_mm <= 1500.0 {
        4
    } else {
        5
    };
    Some(GB151_BAFFLE_MIN_THICKNESS_MM[row][col])
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct TieRodStandardRecord {
    pub standard: &'static str,
    pub max_tube_od_mm: f64,
    pub tie_rod_dia_mm: f64,
    pub min_count: u32,
    pub thread_depth_la_mm: f64,
    pub end_length_lb_mm: f64,
}

/// GB/T 151-2026 表 7-42 壳程公称直径分档上界（mm，前 10 档不含上界，后 8 档含上界）：
/// `<400`, `400~<700`, ..., `2600~<2800`, `2800~<3000`, ..., `3800~≤4000`, `4000~≤5000`, `5000~≤6000`。
pub const GB151_TIE_ROD_SHELL_DN_BANDS_MM: [f64; 18] = [
    400.0, 700.0, 900.0, 1300.0, 1500.0, 1800.0, 2000.0, 2300.0, 2600.0, 2800.0, 3000.0, 3200.0,
    3400.0, 3600.0, 3800.0, 4000.0, 5000.0, 6000.0,
];

/// GB/T 151-2026 表 7-42 拉杆最少数量（行对应表 7-41 拉杆直径 d0 = 10 / 12 / 16 mm，共 18 个 DN 档）。
pub const GB151_TIE_ROD_MIN_COUNTS: [[u32; 18]; 3] = [
    [4, 6, 10, 12, 16, 18, 24, 32, 40, 48, 56, 64, 72, 80, 88, 98, 136, 178],
    [4, 4, 8, 10, 12, 14, 18, 24, 28, 32, 40, 44, 52, 56, 64, 68, 96, 124],
    [4, 4, 6, 6, 8, 10, 12, 14, 16, 20, 24, 26, 28, 32, 36, 40, 56, 74],
];

/// 按 GB/T 151-2026 表 7-41（拉杆直径按换热管外径 d 选取）与表 7-42（最少数量按 DN 选取）查表。
pub fn find_gb151_tie_rod(tube_od_mm: f64, shell_dn_mm: f64) -> Option<TieRodStandardRecord> {
    if !tube_od_mm.is_finite()
        || !shell_dn_mm.is_finite()
        || !(10.0..=57.0).contains(&tube_od_mm)
        || shell_dn_mm <= 0.0
        || shell_dn_mm > 6000.0
    {
        return None;
    }
    // 表 7-41/7-43：10 ≤ d ≤ 14 → d0 = 10（La=13）；14 < d < 25 → d0 = 12（La=16）；25 ≤ d ≤ 57 → d0 = 16（La=22）
    let (row, max_tube_od_mm, tie_rod_dia_mm, thread_depth_la_mm, end_length_lb_mm) =
        if tube_od_mm <= 14.0 {
            (0, 14.0, 10.0, 13.0, 40.0)
        } else if tube_od_mm < 25.0 {
            (1, 24.0, 12.0, 16.0, 50.0)
        } else {
            (2, 57.0, 16.0, 22.0, 60.0)
        };
    let col = if shell_dn_mm < 2800.0 {
        GB151_TIE_ROD_SHELL_DN_BANDS_MM[..10]
            .iter()
            .position(|&upper| shell_dn_mm < upper)?
    } else if shell_dn_mm < 3000.0 {
        10
    } else if shell_dn_mm < 3200.0 {
        11
    } else if shell_dn_mm < 3400.0 {
        12
    } else if shell_dn_mm < 3600.0 {
        13
    } else if shell_dn_mm < 3800.0 {
        14
    } else if shell_dn_mm <= 4000.0 {
        15
    } else if shell_dn_mm <= 5000.0 {
        16
    } else {
        17
    };
    Some(TieRodStandardRecord {
        standard: "GB/T 151-2026",
        max_tube_od_mm,
        tie_rod_dia_mm,
        min_count: GB151_TIE_ROD_MIN_COUNTS[row][col],
        thread_depth_la_mm,
        end_length_lb_mm,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct TubesheetHoleToleranceRecord {
    pub standard: &'static str,
    pub grade: &'static str,
    pub tube_od_mm: f64,
    pub tubesheet_hole_dia_mm: f64,
    pub tubesheet_hole_upper_tol_mm: f64,
    pub baffle_hole_dia_mm: f64,
    pub baffle_hole_upper_tol_mm: f64,
}

/// 按换热管外径、制造级别（`"I"` / `"II"`）与最大无支撑跨距查询 GB/T 151-2026 钢制管束管板（表 7-13/7-14）
/// 与折流板（表 7-31/7-32：d≤32 且 Lmax>900 取 d+0.40/d+0.50，d>32 或 Lmax≤900 取 d+0.70）管孔公差。
/// 注：d=10/12/20/22 为原表未列的派生行（按相邻标准管径插值），供非标管径建模兼容。
pub fn find_gb151_tubesheet_hole_tolerance(
    tube_od_mm: f64,
    grade: &str,
    max_unsupported_span_mm: f64,
) -> Option<TubesheetHoleToleranceRecord> {
    let is_i = grade.trim().eq_ignore_ascii_case("I") || grade.trim() == "1";
    // (tube_od, ts_hole, ts_upper_tol, bf_hole, bf_upper_tol)
    let table: &[(f64, f64, f64, f64, f64)] = if is_i {
        // 表 7-13（钢制 I 级管板）+ 表 7-31（钢制 I 级折流板，tol +0.30/0）
        &[
            (10.0, 10.20, 0.05, 10.40, 0.30),
            (12.0, 12.20, 0.05, 12.40, 0.30),
            (14.0, 14.25, 0.05, 14.40, 0.30),
            (16.0, 16.25, 0.05, 16.40, 0.30),
            (19.0, 19.25, 0.10, 19.40, 0.30),
            (20.0, 20.25, 0.10, 20.40, 0.30),
            (22.0, 22.25, 0.10, 22.40, 0.30),
            (25.0, 25.25, 0.10, 25.40, 0.30),
            (30.0, 30.35, 0.10, 30.40, 0.30),
            (32.0, 32.35, 0.10, 32.40, 0.30),
            (35.0, 35.40, 0.10, 35.70, 0.30),
            (38.0, 38.45, 0.10, 38.70, 0.30),
            (45.0, 45.50, 0.10, 45.70, 0.30),
            (50.0, 50.55, 0.10, 50.70, 0.30),
            (55.0, 55.65, 0.15, 55.70, 0.30),
            (57.0, 57.65, 0.15, 57.70, 0.30),
        ]
    } else {
        // 表 7-14（钢制 II 级管板）+ 表 7-32（钢制 II 级折流板，tol +0.40/0）
        &[
            (10.0, 10.25, 0.05, 10.50, 0.40),
            (12.0, 12.25, 0.05, 12.50, 0.40),
            (14.0, 14.30, 0.05, 14.50, 0.40),
            (16.0, 16.30, 0.05, 16.50, 0.40),
            (19.0, 19.30, 0.10, 19.50, 0.40),
            (20.0, 20.30, 0.10, 20.50, 0.40),
            (22.0, 22.30, 0.10, 22.50, 0.40),
            (25.0, 25.30, 0.10, 25.50, 0.40),
            (30.0, 30.40, 0.10, 30.50, 0.40),
            (32.0, 32.45, 0.10, 32.50, 0.40),
            (35.0, 35.45, 0.10, 35.70, 0.40),
            (38.0, 38.50, 0.10, 38.70, 0.40),
            (45.0, 45.55, 0.10, 45.70, 0.40),
            (50.0, 50.60, 0.10, 50.70, 0.40),
            (55.0, 55.70, 0.15, 55.70, 0.40),
            (57.0, 57.70, 0.15, 57.70, 0.40),
        ]
    };
    let hit = table.iter().find(|r| (r.0 - tube_od_mm).abs() <= 0.2)?;
    let baffle_hole_dia_mm = if hit.0 <= 32.0 && max_unsupported_span_mm <= 900.0 {
        hit.0 + 0.70
    } else {
        hit.3
    };
    Some(TubesheetHoleToleranceRecord {
        standard: "GB/T 151-2026",
        grade: if is_i { "I" } else { "II" },
        tube_od_mm: hit.0,
        tubesheet_hole_dia_mm: hit.1,
        tubesheet_hole_upper_tol_mm: hit.2,
        baffle_hole_dia_mm,
        baffle_hole_upper_tol_mm: hit.4,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gb151_tables_match_verified_anchors() {
        let p25 = find_gb151_tube_pitch(25.0).unwrap();
        assert_eq!(p25.min_pitch_mm, 32.0);
        assert_eq!(p25.u_bend_min_radius_mm, 50.0);
        assert_eq!(find_gb151_tube_pitch(19.0).unwrap().u_bend_min_radius_mm, 40.0);
        assert_eq!(find_gb151_tube_pitch(57.0).unwrap().u_bend_min_radius_mm, 115.0);

        assert_eq!(gb151_baffle_min_thickness_mm(800.0, 750.0), Some(8.0));
        assert_eq!(gb151_baffle_min_thickness_mm(600.0, 1000.0), Some(10.0));
        assert_eq!(gb151_baffle_min_thickness_mm(2200.0, 1800.0), Some(24.0));
        assert_eq!(gb151_baffle_min_thickness_mm(4000.0, 1000.0), Some(24.0));
        assert_eq!(gb151_baffle_min_thickness_mm(5000.0, 1300.0), Some(26.0));
        assert_eq!(gb151_baffle_min_thickness_mm(5500.0, 1600.0), Some(28.0));

        // 表 7-41/7-42：Φ25 → d0=16，DN1500（1500~<1800）→ 最少 10 根；DN2200 + Φ19（d0=12）→ 24 根
        let tr = find_gb151_tie_rod(25.0, 1500.0).unwrap();
        assert_eq!(tr.tie_rod_dia_mm, 16.0);
        assert_eq!(tr.min_count, 10);
        let tr19 = find_gb151_tie_rod(19.0, 2200.0).unwrap();
        assert_eq!(tr19.tie_rod_dia_mm, 12.0);
        assert_eq!(tr19.min_count, 24);
        assert_eq!(tr19.thread_depth_la_mm, 16.0);
        let tr25 = find_gb151_tie_rod(25.0, 5500.0).unwrap();
        assert_eq!(tr25.min_count, 74);
        assert_eq!(tr25.thread_depth_la_mm, 22.0);

        let tol = find_gb151_tubesheet_hole_tolerance(19.0, "I", 1200.0).unwrap();
        assert_eq!(tol.tubesheet_hole_dia_mm, 19.25);
        assert_eq!(tol.tubesheet_hole_upper_tol_mm, 0.10);
        assert_eq!(tol.baffle_hole_dia_mm, 19.40);
        let tol2 = find_gb151_tubesheet_hole_tolerance(25.0, "II", 1200.0).unwrap();
        assert_eq!(tol2.tubesheet_hole_dia_mm, 25.30);
        assert_eq!(tol2.baffle_hole_dia_mm, 25.50);
        let tol_short = find_gb151_tubesheet_hole_tolerance(25.0, "II", 900.0).unwrap();
        assert_eq!(tol_short.baffle_hole_dia_mm, 25.70);
        for &od in &[10.0, 12.0, 20.0, 22.0] {
            assert!(find_gb151_tubesheet_hole_tolerance(od, "I", 1200.0).is_some());
            assert!(find_gb151_tubesheet_hole_tolerance(od, "II", 1200.0).is_some());
        }
    }
}
