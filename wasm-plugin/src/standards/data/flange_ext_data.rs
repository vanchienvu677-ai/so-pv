//! 高压管法兰、高压螺柱与容器设备法兰垫片/螺柱扩展数据表。
//!
//! 覆盖标准：
//! - `HG/T 20592-2009` PN100 / PN160 带颈对焊（WN）管法兰
//! - `HG/T 20613-2009` PN100 / PN160 双头螺柱
//! - `HG/T 20615-2009` Class 900 / Class 2500 带颈对焊（WN）管法兰
//! - `HG/T 20634-2009` Class 900 / Class 2500 螺柱
//! - `NB/T 47024 / 47025 / 47026-2012` 容器设备法兰非金属/缠绕/金属包垫片（对齐 `huyang-pv/vessel_gaskets.rs`）
//! - `NB/T 47027-2012` 容器设备法兰双头螺柱

/// HG/T 20592-2009 PN100 / PN160 带颈对焊（WN）管法兰：
/// 返回 `(od_mm, thk_mm, bolt_circle_mm, bolt_hole_mm, bolt_count, rf_h_mm)`。
pub fn hgt20592_hp_flange(pn: u32, dn: f64) -> Option<(f64, f64, f64, f64, u32, f64)> {
    // (dn, D, C, K, d_hole, n_bolts, rf_h)
    let table: &[(f64, f64, f64, f64, f64, u32, f64)] = match pn {
        100 => &[
            (15.0, 105.0, 20.0, 75.0, 14.0, 4, 2.0),
            (20.0, 130.0, 22.0, 90.0, 18.0, 4, 2.0),
            (25.0, 140.0, 24.0, 100.0, 18.0, 4, 2.0),
            (32.0, 155.0, 24.0, 110.0, 22.0, 4, 2.0),
            (40.0, 170.0, 26.0, 125.0, 22.0, 4, 3.0),
            (50.0, 195.0, 28.0, 145.0, 26.0, 4, 3.0),
            (65.0, 220.0, 30.0, 170.0, 26.0, 8, 3.0),
            (80.0, 230.0, 32.0, 180.0, 26.0, 8, 3.0),
            (100.0, 265.0, 36.0, 210.0, 30.0, 8, 3.0),
            (125.0, 315.0, 40.0, 250.0, 33.0, 8, 3.0),
            (150.0, 355.0, 44.0, 290.0, 33.0, 12, 3.0),
            (200.0, 430.0, 52.0, 360.0, 36.0, 12, 3.0),
            (250.0, 505.0, 60.0, 430.0, 39.0, 12, 3.0),
            (300.0, 585.0, 68.0, 500.0, 42.0, 16, 4.0),
            (350.0, 655.0, 74.0, 560.0, 48.0, 16, 4.0),
            (400.0, 715.0, 80.0, 620.0, 48.0, 16, 4.0),
        ],
        160 => &[
            (15.0, 105.0, 20.0, 75.0, 14.0, 4, 2.0),
            (20.0, 130.0, 22.0, 90.0, 18.0, 4, 2.0),
            (25.0, 140.0, 24.0, 100.0, 18.0, 4, 2.0),
            (32.0, 155.0, 24.0, 110.0, 22.0, 4, 2.0),
            (40.0, 170.0, 28.0, 125.0, 22.0, 4, 3.0),
            (50.0, 195.0, 30.0, 145.0, 26.0, 4, 3.0),
            (65.0, 220.0, 34.0, 170.0, 26.0, 8, 3.0),
            (80.0, 230.0, 36.0, 180.0, 26.0, 8, 3.0),
            (100.0, 265.0, 40.0, 210.0, 30.0, 8, 3.0),
            (125.0, 315.0, 44.0, 250.0, 33.0, 8, 3.0),
            (150.0, 355.0, 50.0, 290.0, 33.0, 12, 3.0),
            (200.0, 430.0, 60.0, 360.0, 36.0, 12, 3.0),
            (250.0, 515.0, 68.0, 430.0, 42.0, 12, 3.0),
            (300.0, 585.0, 78.0, 500.0, 42.0, 16, 4.0),
        ],
        _ => return None,
    };
    table
        .iter()
        .find(|r| (r.0 - dn).abs() < 0.5)
        .map(|r| (r.1, r.2, r.3, r.4, r.5, r.6))
}

/// HG/T 20613-2009 PN100 / PN160 双头螺柱：返回 `(bolt_dia_mm, length_mm, count)`。
pub fn hgt20613_hp_stud(pn: u32, dn: f64) -> Option<(f64, f64, u32)> {
    let table: &[(f64, f64, f64, u32)] = match pn {
        100 => &[
            (15.0, 12.0, 80.0, 4),
            (20.0, 16.0, 95.0, 4),
            (25.0, 16.0, 100.0, 4),
            (32.0, 20.0, 110.0, 4),
            (40.0, 20.0, 115.0, 4),
            (50.0, 24.0, 130.0, 4),
            (65.0, 24.0, 135.0, 8),
            (80.0, 24.0, 140.0, 8),
            (100.0, 27.0, 155.0, 8),
            (125.0, 30.0, 170.0, 8),
            (150.0, 30.0, 180.0, 12),
            (200.0, 33.0, 205.0, 12),
            (250.0, 36.0, 230.0, 12),
            (300.0, 39.0, 255.0, 16),
            (350.0, 45.0, 285.0, 16),
            (400.0, 45.0, 300.0, 16),
        ],
        160 => &[
            (15.0, 12.0, 80.0, 4),
            (20.0, 16.0, 95.0, 4),
            (25.0, 16.0, 100.0, 4),
            (32.0, 20.0, 110.0, 4),
            (40.0, 20.0, 120.0, 4),
            (50.0, 24.0, 135.0, 4),
            (65.0, 24.0, 145.0, 8),
            (80.0, 24.0, 150.0, 8),
            (100.0, 27.0, 165.0, 8),
            (125.0, 30.0, 180.0, 8),
            (150.0, 30.0, 195.0, 12),
            (200.0, 33.0, 220.0, 12),
            (250.0, 39.0, 255.0, 12),
            (300.0, 39.0, 275.0, 16),
        ],
        _ => return None,
    };
    table
        .iter()
        .find(|r| (r.0 - dn).abs() < 0.5)
        .map(|r| (r.1, r.2, r.3))
}

/// HG/T 20615-2009 Class 900 / Class 2500 带颈对焊（WN）管法兰：
/// 返回 `(od_mm, thk_mm, bolt_circle_mm, bolt_hole_mm, bolt_count, rf_h_mm)`。
pub fn hgt20615_hp_flange(class_num: u32, dn: f64) -> Option<(f64, f64, f64, f64, u32, f64)> {
    let table: &[(f64, f64, f64, f64, f64, u32, f64)] = match class_num {
        900 => &[
            (15.0, 120.0, 22.3, 82.6, 22.0, 4, 6.4),
            (20.0, 130.0, 25.4, 88.9, 22.0, 4, 6.4),
            (25.0, 150.0, 28.6, 101.6, 26.0, 4, 6.4),
            (32.0, 160.0, 28.6, 111.1, 26.0, 4, 6.4),
            (40.0, 180.0, 31.8, 123.8, 30.0, 4, 6.4),
            (50.0, 215.0, 38.1, 165.1, 26.0, 8, 6.4),
            (65.0, 245.0, 41.3, 190.5, 30.0, 8, 6.4),
            (80.0, 240.0, 38.1, 190.5, 26.0, 8, 6.4),
            (100.0, 290.0, 44.5, 235.0, 33.0, 8, 6.4),
            (125.0, 350.0, 50.8, 279.4, 36.0, 8, 6.4),
            (150.0, 380.0, 55.6, 317.5, 33.0, 12, 6.4),
            (200.0, 470.0, 63.5, 393.7, 39.0, 12, 6.4),
            (250.0, 545.0, 69.9, 469.9, 39.0, 16, 6.4),
            (300.0, 610.0, 79.4, 533.4, 39.0, 20, 6.4),
            (350.0, 640.0, 85.8, 558.8, 42.0, 20, 6.4),
            (400.0, 705.0, 88.9, 616.0, 45.0, 20, 6.4),
            (450.0, 785.0, 101.6, 685.8, 51.0, 20, 6.4),
            (500.0, 855.0, 108.0, 749.3, 55.0, 20, 6.4),
            (600.0, 1040.0, 139.7, 901.7, 68.0, 20, 6.4),
        ],
        2500 => &[
            (15.0, 135.0, 30.2, 88.9, 22.0, 4, 6.4),
            (20.0, 140.0, 31.8, 95.2, 22.0, 4, 6.4),
            (25.0, 160.0, 35.0, 108.0, 26.0, 4, 6.4),
            (32.0, 185.0, 38.1, 130.2, 30.0, 4, 6.4),
            (40.0, 205.0, 44.5, 146.0, 33.0, 4, 6.4),
            (50.0, 235.0, 50.8, 171.4, 30.0, 8, 6.4),
            (65.0, 265.0, 57.2, 196.8, 33.0, 8, 6.4),
            (80.0, 305.0, 66.7, 228.6, 36.0, 8, 6.4),
            (100.0, 355.0, 76.2, 273.0, 42.0, 8, 6.4),
            (125.0, 420.0, 92.1, 323.8, 48.0, 8, 6.4),
            (150.0, 485.0, 108.0, 368.3, 55.0, 8, 6.4),
            (200.0, 550.0, 127.0, 438.2, 55.0, 12, 6.4),
            (250.0, 675.0, 165.1, 539.8, 68.0, 12, 6.4),
            (300.0, 760.0, 184.2, 619.1, 74.0, 12, 6.4),
        ],
        _ => return None,
    };
    table
        .iter()
        .find(|r| (r.0 - dn).abs() < 0.5)
        .map(|r| (r.1, r.2, r.3, r.4, r.5, r.6))
}

/// HG/T 20634-2009 Class 900 / Class 2500 螺柱：返回 `(bolt_dia_mm, rf_len_mm, rj_len_mm, count)`。
pub fn hgt20634_hp_stud(class_num: u32, dn: f64) -> Option<(f64, f64, f64, u32)> {
    let table: &[(f64, f64, f64, f64, u32)] = match class_num {
        900 => &[
            (15.0, 20.0, 115.0, 120.0, 4),
            (20.0, 20.0, 125.0, 125.0, 4),
            (25.0, 24.0, 135.0, 140.0, 4),
            (32.0, 24.0, 140.0, 140.0, 4),
            (40.0, 27.0, 150.0, 155.0, 4),
            (50.0, 24.0, 160.0, 160.0, 8),
            (65.0, 27.0, 175.0, 175.0, 8),
            (80.0, 24.0, 160.0, 160.0, 8),
            (100.0, 30.0, 185.0, 185.0, 8),
            (125.0, 33.0, 205.0, 210.0, 8),
            (150.0, 30.0, 210.0, 210.0, 12),
            (200.0, 36.0, 240.0, 245.0, 12),
            (250.0, 36.0, 255.0, 255.0, 16),
            (300.0, 36.0, 275.0, 280.0, 20),
            (350.0, 39.0, 295.0, 305.0, 20),
            (400.0, 42.0, 310.0, 320.0, 20),
            (450.0, 48.0, 355.0, 365.0, 20),
            (500.0, 52.0, 375.0, 390.0, 20),
            (600.0, 64.0, 470.0, 490.0, 20),
        ],
        2500 => &[
            (15.0, 20.0, 130.0, 130.0, 4),
            (20.0, 20.0, 135.0, 135.0, 4),
            (25.0, 24.0, 150.0, 150.0, 4),
            (32.0, 27.0, 165.0, 165.0, 4),
            (40.0, 30.0, 185.0, 190.0, 4),
            (50.0, 27.0, 195.0, 200.0, 8),
            (65.0, 30.0, 215.0, 220.0, 8),
            (80.0, 33.0, 245.0, 250.0, 8),
            (100.0, 39.0, 280.0, 290.0, 8),
            (125.0, 45.0, 330.0, 345.0, 8),
            (150.0, 52.0, 380.0, 395.0, 8),
            (200.0, 52.0, 420.0, 435.0, 12),
            (250.0, 64.0, 535.0, 560.0, 12),
            (300.0, 70.0, 595.0, 620.0, 12),
        ],
        _ => return None,
    };
    table
        .iter()
        .find(|r| (r.0 - dn).abs() < 0.5)
        .map(|r| (r.1, r.2, r.3, r.4))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VesselFlangeGasketDims {
    pub standard: &'static str,
    pub dn: f64,
    pub pn_mpa: f64,
    pub inner_d_mm: f64,
    pub outer_d_mm: f64,
    pub thickness_mm: f64,
    pub unit_weight_kg: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VesselFlangeStudDims {
    pub standard: &'static str,
    pub dn: f64,
    pub pn_mpa: f64,
    pub bolt_spec: &'static str,
    pub bolt_dia_mm: f64,
    pub length_mm: f64,
    pub count: u32,
}

/// NB/T 47024 / 47025-2012 容器设备法兰垫片（DN300~DN3000，按 NB/T 47024-2012 表 2 与 NB/T 47025-2012 表 4 精确按 PN×DN 查表）。
/// - PN ≤ 1.6 MPa 且 DN ≤ 2000 优先配非金属软垫（NB/T 47024-2012，δ=3.0 mm）；
/// - PN > 1.6 MPa 或 DN > 2000 优先配金属缠绕垫密封元件尺寸 (D2, D3)（NB/T 47025-2012，δ=4.5 mm）。
pub fn nbt47024_gasket(pn_mpa: f64, dn: f64) -> Option<VesselFlangeGasketDims> {
    nbt47024_gasket_for_std("", pn_mpa, dn)
}

/// 按具体容器法兰标准（`NB/T 47021` 用甲型平焊分子尺寸，`NB/T 47022/47023` 用长颈/乙型分母尺寸）查询容器法兰垫片。
pub fn nbt47024_gasket_for_std(
    flange_std: &str,
    pn_mpa: f64,
    dn: f64,
) -> Option<VesselFlangeGasketDims> {
    const VALID_DNS: &[f64] = &[
        300.0, 350.0, 400.0, 450.0, 500.0, 550.0, 600.0, 650.0, 700.0, 800.0, 900.0, 1000.0,
        1100.0, 1200.0, 1300.0, 1400.0, 1500.0, 1600.0, 1700.0, 1800.0, 1900.0, 2000.0, 2100.0,
        2200.0, 2300.0, 2400.0, 2500.0, 2600.0, 2800.0, 3000.0,
    ];
    let hit_dn = *VALID_DNS.iter().find(|&&d| (d - dn).abs() <= 5.0)?;
    if !pn_mpa.is_finite() || pn_mpa <= 0.0 || pn_mpa > 6.5 {
        return None;
    }
    let is_47021 = flange_std.to_ascii_uppercase().contains("47021");
    let use_spiral = !is_47021 && (pn_mpa > 1.65 || hit_dn > 2000.0);

    let (inner_d, outer_d) = if !use_spiral {
        // NB/T 47024-2012 表 2（非金属软垫片 d, D）
        if pn_mpa <= 0.30 {
            if is_47021 && hit_dn >= 700.0 {
                if hit_dn <= 900.0 {
                    (hit_dn + 3.0, hit_dn + 39.0)
                } else if hit_dn <= 1000.0 {
                    (1004.0, 1044.0)
                } else if hit_dn <= 2000.0 {
                    (hit_dn, hit_dn + 40.0)
                } else {
                    return None;
                }
            } else if hit_dn <= 650.0 {
                // NB/T 47024-2012：PN0.25 DN300~650 按 PN1.0 尺寸选用
                if is_47021 {
                    (hit_dn + 3.0, hit_dn + 39.0)
                } else {
                    (hit_dn + 10.0, hit_dn + 54.0)
                }
            } else if hit_dn <= 900.0 {
                (hit_dn + 3.0, hit_dn + 39.0)
            } else if hit_dn <= 1000.0 {
                (1004.0, 1044.0)
            } else if hit_dn <= 2000.0 {
                (hit_dn, hit_dn + 40.0)
            } else {
                (hit_dn + 5.0, hit_dn + 55.0)
            }
        } else if pn_mpa <= 0.65 {
            if hit_dn <= 400.0 {
                // PN0.6 DN300~400 按 PN1.0 尺寸选用
                if is_47021 {
                    (hit_dn + 3.0, hit_dn + 39.0)
                } else {
                    (hit_dn + 10.0, hit_dn + 54.0)
                }
            } else if hit_dn <= 650.0 {
                (hit_dn + 3.0, hit_dn + 39.0)
            } else if hit_dn <= 1000.0 {
                (hit_dn + 4.0, hit_dn + 44.0)
            } else if hit_dn <= 1200.0 {
                (hit_dn, hit_dn + 40.0)
            } else if hit_dn <= 2600.0 {
                (hit_dn + 5.0, hit_dn + 55.0)
            } else {
                return None;
            }
        } else if pn_mpa <= 1.05 {
            if hit_dn <= 900.0 {
                if is_47021 {
                    if hit_dn <= 450.0 {
                        (hit_dn + 3.0, hit_dn + 39.0)
                    } else {
                        (hit_dn + 4.0, hit_dn + 44.0)
                    }
                } else {
                    (hit_dn + 10.0, hit_dn + 54.0)
                }
            } else if hit_dn <= 1000.0 {
                (1010.0, 1054.0)
            } else if hit_dn <= 1800.0 {
                (hit_dn + 5.0, hit_dn + 55.0)
            } else if hit_dn <= 2600.0 {
                (hit_dn + 27.0, hit_dn + 77.0)
            } else {
                return None;
            }
        } else {
            // PN1.6 MPa
            if hit_dn <= 650.0 {
                if is_47021 {
                    (hit_dn + 4.0, hit_dn + 44.0)
                } else {
                    (hit_dn + 10.0, hit_dn + 54.0)
                }
            } else if hit_dn <= 1000.0 {
                (hit_dn + 15.0, hit_dn + 65.0)
            } else if hit_dn <= 1400.0 {
                (hit_dn + 5.0, hit_dn + 55.0)
            } else if hit_dn <= 1800.0 {
                (hit_dn + 27.0, hit_dn + 77.0)
            } else if hit_dn <= 2600.0 {
                (hit_dn + 29.0, hit_dn + 89.0)
            } else {
                return None;
            }
        }
    } else {
        // NB/T 47025-2012 表 4 缠绕垫片（密封元件内径 D2 与外径 D3）
        if pn_mpa <= 1.05 {
            if hit_dn <= 1800.0 {
                (hit_dn + 15.0, hit_dn + 55.0)
            } else if hit_dn <= 2600.0 {
                (hit_dn + 37.0, hit_dn + 77.0)
            } else {
                return None;
            }
        } else if pn_mpa <= 1.65 {
            if hit_dn <= 2600.0 {
                (hit_dn + 39.0, hit_dn + 89.0)
            } else {
                return None;
            }
        } else if pn_mpa <= 2.55 {
            if hit_dn <= 450.0 {
                (hit_dn + 22.0, hit_dn + 54.0)
            } else if hit_dn <= 800.0 {
                (hit_dn + 25.0, hit_dn + 65.0)
            } else if hit_dn <= 1000.0 {
                (hit_dn + 47.0, hit_dn + 87.0)
            } else if hit_dn <= 1400.0 {
                (hit_dn + 37.0, hit_dn + 77.0)
            } else if hit_dn <= 1600.0 {
                (hit_dn + 39.0, hit_dn + 89.0)
            } else if hit_dn <= 2600.0 {
                (hit_dn + 58.0, hit_dn + 108.0)
            } else {
                return None;
            }
        } else if pn_mpa <= 4.05 {
            if hit_dn <= 600.0 {
                (hit_dn + 25.0, hit_dn + 65.0)
            } else if hit_dn <= 650.0 {
                (697.0, 737.0)
            } else if hit_dn <= 800.0 {
                (hit_dn + 47.0, hit_dn + 87.0)
            } else if hit_dn <= 1000.0 {
                (hit_dn + 49.0, hit_dn + 99.0)
            } else if hit_dn <= 2000.0 {
                (hit_dn + 58.0, hit_dn + 108.0)
            } else {
                return None;
            }
        } else {
            // PN6.4 MPa (DN300~1200)
            if hit_dn <= 400.0 {
                (hit_dn + 25.0, hit_dn + 65.0)
            } else if hit_dn <= 450.0 {
                (497.0, 537.0)
            } else if hit_dn <= 550.0 {
                (hit_dn + 47.0, hit_dn + 87.0)
            } else if hit_dn <= 600.0 {
                (649.0, 699.0)
            } else if hit_dn <= 650.0 {
                (699.0, 749.0)
            } else if hit_dn <= 1200.0 {
                (hit_dn + 68.0, hit_dn + 118.0)
            } else {
                return None;
            }
        }
    };

    let thk = if use_spiral { 4.5 } else { 3.0 };
    // 按 7.85 g/cm³（缠绕钢带）/ 1.6 g/cm³（非金属软垫）计算贴近原表的单重（kg）
    let area_cm2 = std::f64::consts::PI * 0.25 * (outer_d * outer_d - inner_d * inner_d) * 0.01;
    let density_g_cm3 = if use_spiral { 5.2 } else { 1.6 };
    let weight_kg = ((area_cm2 * (thk * 0.1) * density_g_cm3) * 0.001 * 100.0).round() / 100.0;

    Some(VesselFlangeGasketDims {
        standard: if use_spiral {
            "NB/T 47025-2012"
        } else {
            "NB/T 47024-2012"
        },
        dn: hit_dn,
        pn_mpa,
        inner_d_mm: inner_d,
        outer_d_mm: outer_d,
        thickness_mm: thk,
        unit_weight_kg: weight_kg.max(0.05),
    })
}

/// 依据配对容器法兰（NB/T 47021~47023-2012）自身螺栓规格/数量/环厚与 NB/T 47027-2012 表 1~2 计算等长双头螺柱。
pub fn nbt47027_stud_for_flange(
    pn_mpa: f64,
    dn: f64,
    bolt_spec: &'static str,
    bolt_count: u32,
    flange_thk_mm: f64,
    gasket_thk_mm: f64,
) -> Option<VesselFlangeStudDims> {
    let d_digits: String = bolt_spec
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    let dia_u = d_digits.parse::<u32>().ok()?;
    // NB/T 47027-2012 表 2 螺母最大高度 m_max、垫片/露头及螺纹步长
    let (nut_m, pitch, washer_t, step) = match dia_u {
        16 => (16.4, 2.0, 3.0, 5.0),
        20 => (20.4, 2.5, 3.0, 5.0),
        24 => (24.4, 3.0, 4.0, 5.0),
        27 => (27.4, 3.0, 4.0, 5.0),
        30 => (30.4, 3.5, 4.0, 5.0),
        33 => (33.5, 3.5, 5.0, 10.0),
        36 => (36.5, 4.0, 5.0, 10.0),
        42 => (42.5, 4.5, 6.0, 10.0),
        45 => (45.5, 4.5, 6.0, 10.0),
        48 => (48.5, 5.0, 6.0, 10.0),
        52 => (52.5, 5.0, 6.0, 10.0),
        _ => (dia_u as f64 + 0.5, 3.5, 5.0, 10.0),
    };
    // 一对法兰夹紧厚度 + 2 侧重型螺母 + 垫圈 + 2.5 倍螺距外露丝扣（含凹凸面/突面高度余量）
    let grip = 2.0 * flange_thk_mm.max(18.0) + gasket_thk_mm.max(3.0) + 4.0;
    let min_len = grip + 2.0 * (nut_m + washer_t + 2.5 * pitch);
    let std_len = (min_len / step).ceil() * step;
    Some(VesselFlangeStudDims {
        standard: "NB/T 47027-2012",
        dn,
        pn_mpa,
        bolt_spec,
        bolt_dia_mm: dia_u as f64,
        length_mm: std_len,
        count: bolt_count,
    })
}

/// NB/T 47027-2012 容器设备法兰配套双头螺柱（严格联动 NB/T 47023 / 47022 / 47021 法兰本体表的真实螺栓规格与数量，杜绝跨表错配）。
pub fn nbt47027_stud(pn_mpa: f64, dn: f64) -> Option<VesselFlangeStudDims> {
    use crate::standards::vessel_flange::vessel_flange_dims;
    let dims = vessel_flange_dims("NB/T 47023-2012", pn_mpa, dn)
        .or_else(|| vessel_flange_dims("NB/T 47022-2012", pn_mpa, dn))
        .or_else(|| vessel_flange_dims("NB/T 47021-2012", pn_mpa, dn))?;
    let g_thk = if pn_mpa > 1.65 || dn > 2000.0 {
        4.5
    } else {
        3.0
    };
    nbt47027_stud_for_flange(pn_mpa, dn, dims.bolt_spec, dims.bolt_count, dims.thickness_mm, g_thk)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KammprofileGasketDims {
    pub standard: &'static str,
    pub dn: f64,
    pub inner_d_mm: f64,
    pub outer_ring_od_mm: f64,
    pub core_thickness_mm: f64,
    pub unit_weight_kg: f64,
}

/// HG/T 20611-2009 金属齿形组合垫片（对齐 `huyang-pv/vessel_gaskets.rs`）。
pub fn hgt20611_kammprofile_gasket(dn: f64) -> Option<KammprofileGasketDims> {
    const TABLE: &[(f64, f64, f64, f64, f64)] = &[
        (50.0, 61.0, 107.0, 3.0, 0.14),
        (80.0, 90.0, 142.0, 3.0, 0.22),
        (100.0, 115.0, 168.0, 3.0, 0.29),
        (150.0, 169.0, 224.0, 3.0, 0.42),
        (200.0, 220.0, 291.0, 3.0, 0.68),
        (250.0, 274.0, 353.0, 3.0, 0.94),
        (300.0, 325.0, 418.0, 3.0, 1.28),
        (400.0, 408.0, 546.0, 4.0, 2.65),
        (500.0, 510.0, 628.0, 4.0, 3.10),
        (600.0, 612.0, 747.0, 4.0, 4.25),
    ];
    let hit = TABLE
        .iter()
        .min_by(|a, b| (a.0 - dn).abs().total_cmp(&(b.0 - dn).abs()))?;
    if (hit.0 - dn).abs() > 50.0 {
        return None;
    }
    Some(KammprofileGasketDims {
        standard: "HG/T 20611-2009",
        dn: hit.0,
        inner_d_mm: hit.1,
        outer_ring_od_mm: hit.2,
        core_thickness_mm: hit.3,
        unit_weight_kg: hit.4,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RtjGasketDims {
    pub standard: &'static str,
    pub ring_number: &'static str,
    pub dn: f64,
    pub pitch_dia_mm: f64,
    pub width_a_mm: f64,
    pub height_h_mm: f64,
    pub unit_weight_kg: f64,
}

/// HG/T 20612-2009 / ASME B16.20 八角形金属环垫（RTJ，对齐 `huyang-pv/vessel_gaskets.rs`）。
pub fn hgt20612_rtj_gasket(dn: f64, class_num: u32) -> Option<RtjGasketDims> {
    const TABLE: &[(&str, f64, u32, f64, f64, f64, f64)] = &[
        ("R16", 25.0, 0, 50.80, 7.94, 12.70, 0.12),
        ("R20", 40.0, 0, 68.26, 7.94, 12.70, 0.16),
        ("R23", 50.0, 0, 82.55, 11.11, 15.88, 0.34),
        ("R31", 80.0, 0, 123.83, 11.11, 15.88, 0.52),
        ("R37", 100.0, 0, 149.23, 11.11, 15.88, 0.62),
        ("R39", 100.0, 1500, 161.93, 11.11, 15.88, 0.68),
        ("R45", 150.0, 0, 211.14, 11.11, 15.88, 0.88),
        ("R46", 150.0, 1500, 211.14, 12.70, 17.46, 1.12),
        ("R49", 200.0, 0, 269.88, 11.11, 15.88, 1.14),
        ("R53", 250.0, 0, 323.85, 11.11, 15.88, 1.36),
        ("R57", 300.0, 0, 381.00, 11.11, 15.88, 1.60),
        ("R65", 400.0, 0, 469.90, 11.11, 15.88, 1.98),
        ("R73", 500.0, 0, 584.20, 12.70, 17.46, 3.10),
        ("R77", 600.0, 0, 692.15, 15.88, 20.64, 5.45),
    ];
    let hit = if class_num >= 1500 {
        TABLE
            .iter()
            .find(|r| r.2 == 1500 && (r.1 - dn).abs() < 1.0)
            .or_else(|| {
                TABLE
                    .iter()
                    .filter(|r| r.2 == 0)
                    .min_by(|a, b| (a.1 - dn).abs().total_cmp(&(b.1 - dn).abs()))
            })
    } else {
        TABLE
            .iter()
            .filter(|r| r.2 == 0)
            .min_by(|a, b| (a.1 - dn).abs().total_cmp(&(b.1 - dn).abs()))
    }?;
    if (hit.1 - dn).abs() > 50.0 {
        return None;
    }
    Some(RtjGasketDims {
        standard: "HG/T 20612-2009",
        ring_number: hit.0,
        dn: hit.1,
        pitch_dia_mm: hit.3,
        width_a_mm: hit.4,
        height_h_mm: hit.5,
        unit_weight_kg: hit.6,
    })
}

/// NB/T 47026-2012 容器设备法兰金属包垫片（PN ≤ 6.4 MPa）。
pub fn nbt47026_metal_jacketed_gasket(pn_mpa: f64, dn: f64) -> Option<VesselFlangeGasketDims> {
    let mut g = nbt47024_gasket(pn_mpa, dn)?;
    g.standard = "NB/T 47026-2012";
    g.thickness_mm = 3.2;
    g.unit_weight_kg = (g.unit_weight_kg * 0.82 * 100.0).round() / 100.0;
    Some(g)
}

/// ASME B16.47 Series A 大口径钢制管法兰（DN650~DN1200 / NPS 26"~48"，Class 150 / 300 / 600）：
/// 返回 `(od_mm, thk_mm, bolt_circle_mm, bolt_hole_mm, bolt_count, rf_h_mm)`。
pub fn asme_b1647_series_a_flange(
    class_num: u32,
    dn: f64,
) -> Option<(f64, f64, f64, f64, u32, f64)> {
    let table: &[(f64, f64, f64, f64, f64, u32, f64)] = match class_num {
        150 => &[
            (650.0, 870.0, 68.3, 806.4, 35.0, 24, 1.6),
            (700.0, 927.0, 71.4, 863.6, 35.0, 28, 1.6),
            (750.0, 984.0, 74.7, 914.4, 35.0, 28, 1.6),
            (800.0, 1060.0, 81.0, 977.9, 41.0, 28, 1.6),
            (900.0, 1168.0, 90.4, 1085.8, 41.0, 32, 1.6),
            (1000.0, 1289.0, 90.4, 1200.2, 41.0, 36, 1.6),
            (1050.0, 1346.0, 96.8, 1257.3, 41.0, 36, 1.6),
            (1200.0, 1511.0, 108.0, 1422.4, 41.0, 44, 1.6),
        ],
        300 => &[
            (650.0, 972.0, 79.2, 876.3, 44.5, 28, 1.6),
            (700.0, 1035.0, 85.9, 939.8, 44.5, 28, 1.6),
            (750.0, 1092.0, 91.9, 997.0, 47.6, 28, 1.6),
            (800.0, 1149.0, 98.6, 1054.1, 50.8, 28, 1.6),
            (900.0, 1270.0, 104.6, 1168.4, 54.0, 32, 1.6),
            (1000.0, 1238.0, 114.3, 1155.7, 44.5, 32, 1.6),
            (1050.0, 1289.0, 119.1, 1206.5, 44.5, 32, 1.6),
            (1200.0, 1467.0, 133.4, 1371.6, 50.8, 32, 1.6),
        ],
        600 => &[
            (650.0, 1016.0, 108.0, 914.4, 50.8, 28, 6.4),
            (700.0, 1073.0, 111.3, 965.2, 54.0, 28, 6.4),
            (750.0, 1130.0, 114.3, 1022.4, 54.0, 28, 6.4),
            (800.0, 1194.0, 117.3, 1079.5, 60.3, 28, 6.4),
            (900.0, 1314.0, 124.0, 1193.8, 66.7, 28, 6.4),
            (1000.0, 1321.0, 158.8, 1212.8, 60.3, 32, 6.4),
            (1050.0, 1403.0, 168.1, 1282.7, 66.7, 28, 6.4),
            (1200.0, 1594.0, 189.0, 1460.5, 73.0, 32, 6.4),
        ],
        _ => return None,
    };
    table
        .iter()
        .find(|r| (r.0 - dn).abs() < 1.0)
        .map(|r| (r.1, r.2, r.3, r.4, r.5, r.6))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hp_flange_and_stud_anchors() {
        let f100 = hgt20592_hp_flange(100, 100.0).unwrap();
        assert_eq!(f100.0, 265.0);
        assert_eq!(f100.4, 8);
        let s160 = hgt20613_hp_stud(160, 100.0).unwrap();
        assert_eq!(s160.0, 27.0);

        let c900 = hgt20615_hp_flange(900, 100.0).unwrap();
        assert_eq!(c900.0, 290.0);
        let c2500 = hgt20634_hp_stud(2500, 100.0).unwrap();
        assert_eq!(c2500.3, 8);
    }

    #[test]
    fn vessel_flange_gasket_and_stud_anchors() {
        let g = nbt47024_gasket(1.6, 1000.0).unwrap();
        assert_eq!(g.standard, "NB/T 47024-2012");
        assert_eq!(g.inner_d_mm, 1015.0);
        assert_eq!(g.outer_d_mm, 1065.0);

        let g25 = nbt47024_gasket(2.5, 1600.0).unwrap();
        assert_eq!(g25.standard, "NB/T 47025-2012");
        assert_eq!((g25.inner_d_mm, g25.outer_d_mm), (1639.0, 1689.0));

        let st = nbt47027_stud(1.6, 1000.0).unwrap();
        assert_eq!(st.bolt_spec, "M24");
        assert_eq!(st.count, 32);
    }
}
