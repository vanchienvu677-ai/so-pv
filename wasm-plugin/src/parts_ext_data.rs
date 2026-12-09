//! 手孔、封头直边/2:1 EHA 参考表、刚性环支座与轴式吊耳扩展数据表。
//!
//! 覆盖标准：
//! - `HG/T 21529 / 21530 / 21531-2014` 钢制手孔（DN150 / 250）
//! - `GB/T 25198-2023` 封头推荐直边高度、最小成形厚度参考与 2:1 EHA 内面积/容积参考表
//! - `NB/T 47065.5-2018` 刚性环支座（A/B 型关键档位，数据与 `huyang-pv/rigid_ring.rs` 核对一致）
//! - `HG/T 21574-2018` AX 型轴式吊耳（1t ~ 80t 共 12 档）

use std::f64::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HandholeDims {
    pub standard: &'static str,
    pub dn: f64,
    pub rating: &'static str,
    pub pipe_od_mm: f64,
    pub pipe_wall_mm: f64,
    pub flange_od_mm: f64,
    pub flange_thk_mm: f64,
    pub cover_thk_mm: f64,
    pub bolt_circle_mm: f64,
    pub bolt_hole_mm: f64,
    pub bolt_count: u32,
    pub bolt_dia_mm: f64,
    pub bolt_len_mm: f64,
    pub h1_mm: f64,
    pub h2_mm: f64,
}

/// 手孔标准表中是否存在该 DN / PN 组合。
pub fn handhole_combo_ok(standard: &str, dn: f64, rating: &str) -> bool {
    let std_u = standard.to_ascii_uppercase();
    let rat_u = rating.to_ascii_uppercase().replace(' ', "");
    let dn_i = dn.round() as i64;
    if std_u.contains("21529") {
        return rat_u == "PN6" && matches!(dn_i, 150 | 250);
    }
    if std_u.contains("21530") {
        return matches!(rat_u.as_str(), "PN10" | "PN16") && matches!(dn_i, 150 | 250);
    }
    if std_u.contains("21531") {
        return (rat_u == "PN25" && matches!(dn_i, 150 | 250))
            || (matches!(rat_u.as_str(), "PN40" | "PN63") && dn_i == 150);
    }
    false
}

/// HG/T 21529 / 21530 / 21531-2014 钢制手孔尺寸表。
///
/// 标准表只覆盖 DN150 / DN250；DN200 保留旧项目兼容行并标注为非标准，
/// 新建设计由 `manhole.rs` 的参数校验拒绝。
pub fn handhole_dims(standard: &str, dn: f64, rating: &str) -> HandholeDims {
    let std_u = standard.to_ascii_uppercase();
    let rat_u = rating.to_ascii_uppercase();
    let snap_dn = if dn >= 225.0 {
        250.0
    } else if dn >= 175.0 {
        200.0
    } else {
        150.0
    };

    macro_rules! hh {
        ($std:expr, $dn:expr, $rating:expr, $od:expr, $wall:expr, $fd:expr, $ft:expr,
         $ct:expr, $bc:expr, $bh:expr, $bn:expr, $bd:expr, $bl:expr, $h1:expr, $h2:expr) => {
            HandholeDims {
                standard: $std,
                dn: $dn,
                rating: $rating,
                pipe_od_mm: $od,
                pipe_wall_mm: $wall,
                flange_od_mm: $fd,
                flange_thk_mm: $ft,
                cover_thk_mm: $ct,
                bolt_circle_mm: $bc,
                bolt_hole_mm: $bh,
                bolt_count: $bn,
                bolt_dia_mm: $bd,
                bolt_len_mm: $bl,
                h1_mm: $h1,
                h2_mm: $h2,
            }
        };
    }

    if std_u.contains("21531") {
        // HG/T 21531-2014 带颈对焊法兰手孔（PN25 / PN40 / PN63）。
        if rat_u.contains("63") {
            return match snap_dn as u32 {
                250 => hh!(
                    "HG/T 21531-2014",
                    250.0,
                    "PN63",
                    273.0,
                    8.0,
                    425.0,
                    32.0,
                    30.0,
                    370.0,
                    32.0,
                    12,
                    27.0,
                    140.0,
                    210.0,
                    98.0
                ),
                200 => hh!(
                    "HG/T 21531-2014",
                    200.0,
                    "PN63",
                    219.1,
                    7.0,
                    375.0,
                    34.0,
                    32.0,
                    320.0,
                    30.0,
                    12,
                    27.0,
                    140.0,
                    195.0,
                    96.0
                ),
                _ => hh!(
                    "HG/T 21531-2014",
                    150.0,
                    "PN63",
                    159.0,
                    9.0,
                    345.0,
                    36.0,
                    34.0,
                    280.0,
                    36.0,
                    8,
                    30.0,
                    155.0,
                    200.0,
                    102.0
                ),
            };
        }
        if rat_u.contains("40") {
            return match snap_dn as u32 {
                250 => hh!(
                    "HG/T 21531-2014",
                    250.0,
                    "PN40",
                    273.0,
                    8.0,
                    425.0,
                    32.0,
                    30.0,
                    370.0,
                    32.0,
                    12,
                    27.0,
                    140.0,
                    210.0,
                    98.0
                ),
                200 => hh!(
                    "HG/T 21531-2014",
                    200.0,
                    "PN40",
                    219.1,
                    6.5,
                    360.0,
                    30.0,
                    28.0,
                    310.0,
                    26.0,
                    12,
                    24.0,
                    125.0,
                    195.0,
                    96.0
                ),
                _ => hh!(
                    "HG/T 21531-2014",
                    150.0,
                    "PN40",
                    159.0,
                    7.0,
                    300.0,
                    28.0,
                    26.0,
                    250.0,
                    28.0,
                    8,
                    24.0,
                    125.0,
                    190.0,
                    94.0
                ),
            };
        }
        return match snap_dn as u32 {
            250 => hh!(
                "HG/T 21531-2014",
                250.0,
                "PN25",
                273.0,
                8.0,
                425.0,
                32.0,
                30.0,
                370.0,
                32.0,
                12,
                27.0,
                140.0,
                210.0,
                98.0
            ),
            200 => hh!(
                "HG/T 21531-2014",
                200.0,
                "PN25",
                219.1,
                6.5,
                360.0,
                30.0,
                28.0,
                310.0,
                26.0,
                12,
                24.0,
                125.0,
                195.0,
                96.0
            ),
            _ => hh!(
                "HG/T 21531-2014",
                150.0,
                "PN25",
                159.0,
                6.0,
                300.0,
                28.0,
                26.0,
                250.0,
                28.0,
                8,
                24.0,
                125.0,
                180.0,
                94.0
            ),
        };
    }

    if std_u.contains("21530") {
        // HG/T 21530-2014 带颈平焊法兰手孔（PN10 / PN16）。
        if rat_u.contains("10") && !rat_u.contains("16") {
            return match snap_dn as u32 {
                250 => hh!(
                    "HG/T 21530-2014",
                    250.0,
                    "PN10",
                    273.0,
                    8.0,
                    395.0,
                    26.0,
                    24.0,
                    350.0,
                    26.0,
                    12,
                    20.0,
                    110.0,
                    190.0,
                    92.0
                ),
                200 => hh!(
                    "HG/T 21530-2014",
                    200.0,
                    "PN10",
                    219.1,
                    6.0,
                    340.0,
                    24.0,
                    22.0,
                    295.0,
                    22.0,
                    12,
                    20.0,
                    105.0,
                    180.0,
                    90.0
                ),
                _ => hh!(
                    "HG/T 21530-2014",
                    150.0,
                    "PN10",
                    159.0,
                    4.5,
                    285.0,
                    22.0,
                    20.0,
                    240.0,
                    22.0,
                    8,
                    20.0,
                    105.0,
                    160.0,
                    88.0
                ),
            };
        }
        return match snap_dn as u32 {
            250 => hh!(
                "HG/T 21530-2014",
                250.0,
                "PN16",
                273.0,
                8.0,
                405.0,
                26.0,
                24.0,
                355.0,
                26.0,
                12,
                24.0,
                120.0,
                200.0,
                92.0
            ),
            200 => hh!(
                "HG/T 21530-2014",
                200.0,
                "PN16",
                219.1,
                6.0,
                340.0,
                24.0,
                22.0,
                295.0,
                22.0,
                12,
                20.0,
                105.0,
                180.0,
                90.0
            ),
            _ => hh!(
                "HG/T 21530-2014",
                150.0,
                "PN16",
                159.0,
                6.0,
                285.0,
                22.0,
                20.0,
                240.0,
                22.0,
                8,
                20.0,
                105.0,
                170.0,
                88.0
            ),
        };
    }

    // HG/T 21529-2014 板式平焊法兰手孔（PN6）。
    match snap_dn as u32 {
        250 => hh!(
            "HG/T 21529-2014",
            250.0,
            "PN6",
            273.0,
            8.0,
            375.0,
            24.0,
            20.0,
            335.0,
            22.0,
            12,
            16.0,
            95.0,
            190.0,
            88.0
        ),
        200 => hh!(
            "HG/T 21529-2014",
            200.0,
            "PN6",
            219.1,
            6.0,
            340.0,
            20.0,
            18.0,
            295.0,
            22.0,
            8,
            20.0,
            95.0,
            175.0,
            86.0
        ),
        _ => hh!(
            "HG/T 21529-2014",
            150.0,
            "PN6",
            159.0,
            4.5,
            265.0,
            20.0,
            16.0,
            225.0,
            18.0,
            8,
            16.0,
            90.0,
            160.0,
            84.0
        ),
    }
}

/// GB/T 25198-2023 封头推荐直边高度 h2（mm）。
pub fn recommended_straight_flange_mm(head_type: &str, nominal_thickness_mm: f64) -> f64 {
    match head_type.trim().to_ascii_uppercase().as_str() {
        "EHS" | "SPHERICAL" => 25.0,
        "THA" | "THB" | "DISHED" => {
            if nominal_thickness_mm > 16.0 {
                40.0
            } else {
                25.0
            }
        }
        _ => {
            // EHA / EHB 2:1 标准椭圆封头按壁厚分档
            if nominal_thickness_mm <= 10.0 {
                25.0
            } else if nominal_thickness_mm <= 26.0 {
                40.0
            } else {
                50.0
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EhaRefRow {
    pub dn: f64,
    pub hi_mm: f64,
    pub default_h2_mm: f64,
    pub inner_area_m2: f64,
    pub inner_volume_m3: f64,
}

/// GB/T 25198-2023 2:1 EHA 椭圆封头标准公称直径参考表（DN300~DN5000，共 29 档）。
pub fn eha_ref_row(dn: f64) -> Option<EhaRefRow> {
    const DNS: &[f64] = &[
        300.0, 350.0, 400.0, 450.0, 500.0, 600.0, 700.0, 800.0, 900.0, 1000.0, 1100.0, 1200.0,
        1300.0, 1400.0, 1500.0, 1600.0, 1800.0, 2000.0, 2200.0, 2400.0, 2600.0, 2800.0, 3000.0,
        3200.0, 3400.0, 3600.0, 4000.0, 4500.0, 5000.0,
    ];
    let hit = *DNS.iter().find(|&&d| (d - dn).abs() < 1.0)?;
    let hi = hit * 0.25;
    let h2 = if hit <= 2000.0 { 25.0 } else { 40.0 };
    let r = hit * 0.5;
    const ELL_AREA_FACTOR: f64 = 1.380_172_998;
    let area = (PI * r * r * ELL_AREA_FACTOR + PI * hit * h2) * 1e-6;
    let vol = ((2.0 / 3.0) * PI * r * r * hi + PI * r * r * h2) * 1e-9;
    Some(EhaRefRow {
        dn: hit,
        hi_mm: hi,
        default_h2_mm: h2,
        inner_area_m2: (area * 1000.0).round() / 1000.0,
        inner_volume_m3: (vol * 10000.0).round() / 10000.0,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RingSupportDims {
    pub series: &'static str,
    pub di_mm: f64,
    pub ring_width_mm: f64,
    pub height_h_mm: f64,
    pub ring_thk_mm: f64,
    pub ear_count: u32,
    pub bolt_dia_mm: u32,
    pub mass_kg: f64,
}

/// NB/T 47065.5-2018 刚性环支座（A 型轻型 / B 型重型，DN600~DN4000，与 `huyang-pv/rigid_ring.rs` 一致）。
pub fn ring_support_dims(series: &str, di_mm: f64) -> RingSupportDims {
    let is_b = series.trim().eq_ignore_ascii_case("B");
    // (dn, ring_w, H, delta_c, ear_count, bolt_m, mass_kg)
    let table: &[(f64, f64, f64, f64, u32, u32, f64)] = if is_b {
        &[
            (600.0, 130.0, 340.0, 18.0, 2, 24, 150.0),
            (800.0, 135.0, 370.0, 18.0, 3, 24, 215.0),
            (1000.0, 140.0, 400.0, 18.0, 4, 24, 288.0),
            (1200.0, 150.0, 435.0, 20.0, 4, 24, 380.0),
            (1400.0, 160.0, 470.0, 24.0, 4, 30, 533.0),
            (1600.0, 170.0, 530.0, 26.0, 4, 30, 681.0),
            (1800.0, 180.0, 570.0, 28.0, 4, 30, 839.0),
            (2000.0, 200.0, 600.0, 30.0, 4, 30, 1079.0),
            (2200.0, 220.0, 630.0, 32.0, 4, 30, 1339.0),
            (2400.0, 240.0, 670.0, 34.0, 4, 30, 1649.0),
            (2600.0, 260.0, 700.0, 36.0, 4, 30, 1996.0),
            (2800.0, 280.0, 730.0, 38.0, 4, 36, 2417.0),
            (3000.0, 300.0, 770.0, 40.0, 4, 36, 2873.0),
            (3200.0, 310.0, 800.0, 42.0, 4, 36, 3273.0),
            (3600.0, 350.0, 870.0, 46.0, 4, 42, 4435.0),
            (4000.0, 390.0, 950.0, 50.0, 4, 42, 5906.0),
            (5000.0, 410.0, 660.0, 42.0, 8, 42, 6625.0),
            (6000.0, 450.0, 790.0, 52.0, 8, 48, 10649.0),
            (7000.0, 500.0, 930.0, 64.0, 8, 56, 16960.0),
            (8000.0, 550.0, 1150.0, 76.0, 8, 64, 25695.0),
        ]
    } else {
        &[
            (600.0, 90.0, 330.0, 16.0, 2, 24, 95.0),
            (800.0, 90.0, 350.0, 16.0, 3, 24, 138.0),
            (1000.0, 100.0, 370.0, 18.0, 4, 24, 217.0),
            (1200.0, 110.0, 400.0, 20.0, 4, 24, 289.0),
            (1400.0, 120.0, 420.0, 22.0, 4, 24, 370.0),
            (1600.0, 140.0, 440.0, 24.0, 4, 30, 500.0),
            (1800.0, 150.0, 480.0, 26.0, 4, 30, 630.0),
            (2000.0, 170.0, 510.0, 28.0, 4, 30, 821.0),
            (2200.0, 180.0, 530.0, 30.0, 4, 30, 987.0),
            (2400.0, 200.0, 560.0, 32.0, 4, 30, 1240.0),
            (2600.0, 215.0, 580.0, 34.0, 4, 30, 1475.0),
            (2800.0, 230.0, 600.0, 36.0, 4, 30, 1741.0),
            (3000.0, 255.0, 620.0, 38.0, 4, 30, 2137.0),
            (3200.0, 265.0, 640.0, 40.0, 4, 36, 2479.0),
            (3600.0, 300.0, 720.0, 44.0, 4, 36, 3423.0),
            (4000.0, 335.0, 820.0, 48.0, 4, 42, 4636.0),
            (5000.0, 300.0, 620.0, 40.0, 8, 42, 4539.0),
            (6000.0, 350.0, 700.0, 48.0, 8, 42, 7313.0),
            (7000.0, 400.0, 800.0, 58.0, 8, 42, 11582.0),
            (8000.0, 450.0, 900.0, 68.0, 8, 42, 17140.0),
        ]
    };
    let hit = table
        .iter()
        .find(|r| r.0 >= di_mm - 1e-6)
        .unwrap_or_else(|| table.last().unwrap());
    RingSupportDims {
        series: if is_b { "B" } else { "A" },
        di_mm: hit.0,
        ring_width_mm: hit.1,
        height_h_mm: hit.2,
        ring_thk_mm: hit.3,
        ear_count: hit.4,
        bolt_dia_mm: hit.5,
        mass_kg: hit.6,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrunnionLugDims {
    pub load_ton: f64,
    pub pipe_od_mm: f64,
    pub pipe_thk_mm: f64,
    pub length_l_mm: f64,
    pub end_plate_od_mm: f64,
    pub end_plate_thk_mm: f64,
    pub pad_od_mm: f64,
    pub pad_thk_mm: f64,
}

/// HG/T 21574-2018 AX 型轴式吊耳（1t ~ 80t 共 12 档）。
pub fn ax_trunnion_lug_dims(load_ton: f64) -> TrunnionLugDims {
    // (load_ton, pipe_od, pipe_thk, L, end_od, end_thk, pad_od, pad_thk)
    const TABLE: &[(f64, f64, f64, f64, f64, f64, f64, f64)] = &[
        (1.0, 60.0, 6.0, 120.0, 90.0, 8.0, 140.0, 8.0),
        (2.0, 76.0, 7.0, 130.0, 110.0, 10.0, 170.0, 10.0),
        (3.0, 89.0, 8.0, 140.0, 125.0, 10.0, 190.0, 10.0),
        (5.0, 114.0, 10.0, 160.0, 155.0, 12.0, 230.0, 12.0),
        (8.0, 140.0, 12.0, 180.0, 185.0, 14.0, 280.0, 14.0),
        (10.0, 159.0, 14.0, 200.0, 210.0, 16.0, 310.0, 16.0),
        (15.0, 194.0, 16.0, 220.0, 250.0, 18.0, 360.0, 18.0),
        (20.0, 219.0, 18.0, 240.0, 280.0, 20.0, 410.0, 20.0),
        (30.0, 273.0, 20.0, 270.0, 340.0, 22.0, 490.0, 22.0),
        (40.0, 325.0, 24.0, 300.0, 400.0, 24.0, 560.0, 24.0),
        (60.0, 377.0, 28.0, 340.0, 460.0, 28.0, 650.0, 28.0),
        (80.0, 426.0, 32.0, 380.0, 520.0, 32.0, 740.0, 32.0),
    ];
    let hit = TABLE
        .iter()
        .find(|r| r.0 >= load_ton - 1e-6)
        .unwrap_or_else(|| TABLE.last().unwrap());
    TrunnionLugDims {
        load_ton: hit.0,
        pipe_od_mm: hit.1,
        pipe_thk_mm: hit.2,
        length_l_mm: hit.3,
        end_plate_od_mm: hit.4,
        end_plate_thk_mm: hit.5,
        pad_od_mm: hit.6,
        pad_thk_mm: hit.7,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handhole_head_ring_and_ax_lug_anchors() {
        let hh = handhole_dims("HG/T 21530-2014", 200.0, "PN16");
        assert_eq!(hh.flange_od_mm, 340.0);
        assert_eq!(hh.bolt_count, 12);

        assert_eq!(recommended_straight_flange_mm("EHA", 14.0), 40.0);
        assert_eq!(recommended_straight_flange_mm("EHA", 30.0), 50.0);
        let eha = eha_ref_row(2400.0).unwrap();
        assert_eq!(eha.hi_mm, 600.0);
        assert!(eha.inner_volume_m3 > 1.9);

        let rr = ring_support_dims("A", 2000.0);
        assert_eq!(rr.ear_count, 4);
        assert_eq!(rr.mass_kg, 821.0);

        let ax = ax_trunnion_lug_dims(10.0);
        assert_eq!(ax.pipe_od_mm, 159.0);
    }
}
