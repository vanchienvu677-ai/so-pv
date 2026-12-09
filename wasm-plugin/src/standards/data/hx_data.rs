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
        u_bend_min_radius_mm: 28.0,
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
        u_bend_min_radius_mm: 38.0,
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
        u_bend_min_radius_mm: 44.0,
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
        u_bend_min_radius_mm: 64.0,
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
        u_bend_min_radius_mm: 114.0,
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

pub const GB151_BAFFLE_MIN_THICKNESS_MM: [[f64; 6]; 6] = [
    [3.0, 4.0, 5.0, 8.0, 10.0, 10.0],
    [4.0, 5.0, 6.0, 8.0, 10.0, 12.0],
    [5.0, 6.0, 8.0, 10.0, 12.0, 16.0],
    [6.0, 8.0, 10.0, 12.0, 16.0, 16.0],
    [8.0, 10.0, 12.0, 16.0, 20.0, 20.0],
    [8.0, 12.0, 14.0, 18.0, 20.0, 22.0],
];

pub fn gb151_baffle_min_thickness_mm(shell_dn_mm: f64, unsupported_span_mm: f64) -> Option<f64> {
    if !shell_dn_mm.is_finite()
        || !unsupported_span_mm.is_finite()
        || shell_dn_mm <= 0.0
        || unsupported_span_mm <= 0.0
    {
        return None;
    }
    let row = if shell_dn_mm <= 300.0 {
        0
    } else if shell_dn_mm <= 700.0 {
        1
    } else if shell_dn_mm <= 1000.0 {
        2
    } else if shell_dn_mm <= 1500.0 {
        3
    } else if shell_dn_mm <= 2000.0 {
        4
    } else {
        5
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

pub const GB151_TIE_ROD_SHELL_DN_BANDS_MM: [f64; 9] = [
    400.0, 700.0, 900.0, 1300.0, 1500.0, 1800.0, 2000.0, 2300.0, 2600.0,
];

pub const GB151_TIE_ROD_MIN_COUNTS: [[u32; 9]; 3] = [
    [4, 6, 10, 12, 16, 18, 24, 28, 32],
    [4, 4, 8, 10, 12, 14, 18, 20, 24],
    [4, 4, 6, 6, 8, 10, 12, 14, 16],
];

pub fn find_gb151_tie_rod(tube_od_mm: f64, shell_dn_mm: f64) -> Option<TieRodStandardRecord> {
    if !tube_od_mm.is_finite()
        || !shell_dn_mm.is_finite()
        || !(10.0..=57.0).contains(&tube_od_mm)
        || shell_dn_mm <= 0.0
        || shell_dn_mm > 2600.0
    {
        return None;
    }
    let (row, max_tube_od_mm) = if tube_od_mm <= 14.0 {
        (0, 14.0)
    } else if tube_od_mm <= 25.0 {
        (1, 25.0)
    } else {
        (2, 57.0)
    };
    let (tie_rod_dia_mm, thread_depth_la_mm, end_length_lb_mm) = if shell_dn_mm <= 400.0 {
        (10.0, 13.0, 40.0)
    } else if shell_dn_mm <= 900.0 {
        (12.0, 15.0, 50.0)
    } else if shell_dn_mm <= 2000.0 {
        (16.0, 20.0, 60.0)
    } else {
        (20.0, 25.0, 70.0)
    };
    let col = GB151_TIE_ROD_SHELL_DN_BANDS_MM
        .iter()
        .position(|&upper| shell_dn_mm <= upper)?;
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

/// 按换热管外径与制造级别（`"I"` / `"II"`）查询 GB/T 151-2026 管板与折流板管孔公差。
pub fn find_gb151_tubesheet_hole_tolerance(
    tube_od_mm: f64,
    grade: &str,
) -> Option<TubesheetHoleToleranceRecord> {
    let is_i = grade.trim().eq_ignore_ascii_case("I") || grade.trim() == "1";
    // (tube_od, ts_hole, ts_tol, bf_hole, bf_tol)
    let table: &[(f64, f64, f64, f64, f64)] = if is_i {
        &[
            (14.0, 14.25, 0.05, 14.40, 0.30),
            (16.0, 16.25, 0.05, 16.40, 0.30),
            (19.0, 19.25, 0.05, 19.40, 0.30),
            (25.0, 25.25, 0.05, 25.40, 0.30),
            (32.0, 32.40, 0.05, 32.40, 0.30),
            (38.0, 38.45, 0.05, 38.70, 0.30),
            (45.0, 45.45, 0.05, 45.70, 0.30),
            (57.0, 57.65, 0.05, 57.70, 0.30),
        ]
    } else {
        &[
            (14.0, 14.40, 0.15, 14.6, 0.40),
            (16.0, 16.40, 0.20, 16.6, 0.40),
            (19.0, 19.40, 0.20, 19.6, 0.40),
            (25.0, 25.40, 0.20, 25.8, 0.40),
            (32.0, 32.50, 0.30, 32.8, 0.45),
            (38.0, 38.50, 0.30, 38.8, 0.45),
            (45.0, 45.50, 0.40, 45.8, 0.50),
            (57.0, 57.70, 0.40, 58.0, 0.50),
        ]
    };
    let hit = table.iter().find(|r| (r.0 - tube_od_mm).abs() <= 0.2)?;
    Some(TubesheetHoleToleranceRecord {
        standard: "GB/T 151-2026",
        grade: if is_i { "I" } else { "II" },
        tube_od_mm: hit.0,
        tubesheet_hole_dia_mm: hit.1,
        tubesheet_hole_upper_tol_mm: hit.2,
        baffle_hole_dia_mm: hit.3,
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

        assert_eq!(gb151_baffle_min_thickness_mm(800.0, 750.0), Some(8.0));
        assert_eq!(gb151_baffle_min_thickness_mm(2200.0, 1800.0), Some(22.0));

        let tr = find_gb151_tie_rod(25.0, 1500.0).unwrap();
        assert_eq!(tr.tie_rod_dia_mm, 16.0);
        assert_eq!(tr.min_count, 12);

        let tol = find_gb151_tubesheet_hole_tolerance(19.0, "I").unwrap();
        assert_eq!(tol.tubesheet_hole_dia_mm, 19.25);
    }
}
