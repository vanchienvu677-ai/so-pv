//! 手孔、封头直边/2:1 EHA 参考表、刚性环支座与轴式吊耳扩展数据表。
//!
//! 覆盖标准：
//! - `HG/T 21529 / 21530 / 21531-2014` 钢制手孔（DN150 / 250）
//! - `GB/T 25198-2023` 封头推荐直边高度、最小成形厚度参考与 2:1 EHA 内面积/容积参考表
//! - `NB/T 47065.5-2018` 刚性环支座（A/B 型全 38 档，表 3/表 4）
//! - `HG/T 21574-2018` 表 10.0.2 AXA/AXB/AXC 轴式吊耳（10t ~ 300t 共 12 档）

#[cfg(test)]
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
    /// 盖板厚度 b1（不是盖板凸台厚度 b2）
    pub cover_thk_mm: f64,
    pub bolt_circle_mm: f64,
    /// 螺栓孔直径（按 M 规格取孔，不是表 2.0.3 的 b2）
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
    if std_u.contains("21528") || std_u.contains("21533") {
        // HG/T 21528-2014 常压手孔 / HG/T 21533-2014 常压快开手孔
        return matches!(dn_i, 150 | 250)
            && (rat_u.is_empty() || rat_u == "常压" || rat_u == "PN0" || rat_u == "ATM");
    }
    if std_u.contains("21529") || std_u.contains("21535") {
        // HG/T 21529-2014 板式平焊法兰手孔 / HG/T 21535-2014 回转盖快开手孔
        return rat_u == "PN6" && matches!(dn_i, 150 | 250);
    }
    if std_u.contains("21534") {
        // HG/T 21534-2014 旋柄快开手孔（表 2.0.3 仅覆盖 PN2.5）
        return matches!(dn_i, 150 | 250) && (rat_u == "PN2.5" || rat_u == "PN0.25");
    }
    if std_u.contains("21530") {
        return matches!(rat_u.as_str(), "PN10" | "PN16") && matches!(dn_i, 150 | 250);
    }
    if std_u.contains("21532") {
        // HG/T 21532-2014 回转盖带颈对焊法兰手孔（表 2.0.3 仅覆盖 DN250 × PN40/PN63）
        return dn_i == 250 && matches!(rat_u.as_str(), "PN40" | "PN63");
    }
    if std_u.contains("21531") {
        // HG/T 21531-2014 带颈对焊法兰手孔
        return (rat_u == "PN25" && matches!(dn_i, 150 | 250))
            || (matches!(rat_u.as_str(), "PN40" | "PN63") && dn_i == 150);
    }
    false
}

/// HG/T 21528~21535-2014 钢制手孔尺寸表。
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

    if std_u.contains("21528") {
        // HG/T 21528-2014 表 2.0.3 常压手孔（全平面 FF，8/12×M16 螺栓）
        return match snap_dn as u32 {
            250 => hh!(
                "HG/T 21528-2014",
                250.0,
                "常压",
                273.0,
                6.5,
                350.0,
                12.0,
                8.0,
                320.0,
                18.0,
                12,
                16.0,
                45.0,
                120.0,
                74.0
            ),
            _ => hh!(
                "HG/T 21528-2014",
                150.0,
                "常压",
                159.0,
                4.5,
                235.0,
                10.0,
                6.0,
                205.0,
                18.0,
                8,
                16.0,
                40.0,
                100.0,
                72.0
            ),
        };
    }

    if std_u.contains("21533") {
        // HG/T 21533-2014 表 2.0.3 常压快开手孔（GF 槽平面，压紧横杆 + 1×M16×130 活节螺栓，无周边螺栓孔）
        // 原表仅给 b=8/10（记入 cover_thk）与 D/H1/H2；flange_thk=10/12 为建模派生值，无原表依据。
        return match snap_dn as u32 {
            250 => hh!(
                "HG/T 21533-2014",
                250.0,
                "常压",
                273.0,
                6.5,
                292.0,
                12.0,
                10.0,
                0.0,
                0.0,
                0,
                0.0,
                0.0,
                120.0,
                127.0
            ),
            _ => hh!(
                "HG/T 21533-2014",
                150.0,
                "常压",
                159.0,
                4.5,
                175.0,
                10.0,
                8.0,
                0.0,
                0.0,
                0,
                0.0,
                0.0,
                100.0,
                125.0
            ),
        };
    }

    if std_u.contains("21534") {
        // HG/T 21534-2014 表 2.0.3 旋柄快开手孔（PN2.5，TG 榫槽面，中央丝杠压紧，无周边螺栓孔）
        // 原表列：D=195/300、s=10/14、b=20/24（盖厚）、H1=110/130、H2≈170/227；
        // pipe_od=170/278 与 flange_thk=16/20 为建模派生值（原表未列筒体外径/法兰厚），无原表依据。
        return match snap_dn as u32 {
            250 => hh!(
                "HG/T 21534-2014",
                250.0,
                "PN2.5",
                278.0,
                14.0,
                300.0,
                20.0,
                24.0,
                0.0,
                0.0,
                0,
                0.0,
                0.0,
                130.0,
                227.0
            ),
            _ => hh!(
                "HG/T 21534-2014",
                150.0,
                "PN2.5",
                170.0,
                10.0,
                195.0,
                16.0,
                20.0,
                0.0,
                0.0,
                0,
                0.0,
                0.0,
                110.0,
                170.0
            ),
        };
    }

    if std_u.contains("21535") {
        // HG/T 21535-2014 表 2.0.3 回转盖快开手孔（PN6，FS/TG，4×M20/M24 活节螺栓）
        // 原表列 D/D1/D2/b/b1/b2/H1 均按表；h2=90/100 为建模派生值（原表无 H2 列），无原表依据。
        return match snap_dn as u32 {
            250 => hh!(
                "HG/T 21535-2014",
                250.0,
                "PN6",
                273.0,
                8.0,
                396.0,
                22.0,
                24.0,
                350.0,
                26.0,
                4,
                24.0,
                120.0,
                145.0,
                100.0
            ),
            _ => hh!(
                "HG/T 21535-2014",
                150.0,
                "PN6",
                159.0,
                6.0,
                270.0,
                18.0,
                18.0,
                230.0,
                22.0,
                4,
                20.0,
                100.0,
                125.0,
                90.0
            ),
        };
    }

    if std_u.contains("21532") {
        // HG/T 21532-2014 表 2.0.3 回转盖带颈对焊法兰手孔（仅覆盖 DN250 × PN40 / PN63，RF）
        if rat_u.contains("63") {
            return hh!(
                "HG/T 21532-2014",
                250.0,
                "PN63",
                273.0,
                14.0,
                470.0,
                46.0,
                44.0,
                400.0,
                36.0,
                12,
                33.0,
                180.0,
                230.0,
                126.0
            );
        }
        return hh!(
            "HG/T 21532-2014",
            250.0,
            "PN40",
            273.0,
            10.0,
            450.0,
            38.0,
            36.0,
            385.0,
            33.0,
            12,
            30.0,
            155.0,
            220.0,
            118.0
        );
    }

    if std_u.contains("21531") {
        // HG/T 21531-2014 带颈对焊法兰手孔（PN25 / PN40 / PN63）。
        if rat_u.contains("63") {
            // PN63 仅覆盖 DN150（M30 螺栓孔 Φ33）
            return hh!(
                "HG/T 21531-2014",
                150.0,
                "PN63",
                159.0,
                9.0,
                345.0,
                36.0,
                34.0,
                280.0,
                33.0,
                8,
                30.0,
                155.0,
                200.0,
                102.0
            );
        }
        if rat_u.contains("40") {
            // PN40 仅覆盖 DN150（M24 螺栓孔 Φ26，表 2.0.3 RF 突面螺柱 M24×140）
            return hh!(
                "HG/T 21531-2014",
                150.0,
                "PN40",
                159.0,
                7.0,
                300.0,
                28.0,
                26.0,
                250.0,
                26.0,
                8,
                24.0,
                140.0,
                190.0,
                94.0
            );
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
                30.0,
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
                26.0,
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
                    22.0,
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
            18.0,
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

/// GB/T 25198-2023 5.1.2 封头推荐直边高度 h2（mm）：
/// - 球冠形封头（SDH）与半球形封头（HHA）默认无直边（0 mm）；
/// - 椭圆形（EHA/EHB）、碟形（THA/THB）等带直边封头：D ≤ 2000 → 25 mm；D > 2000 → 40 mm；
///   设计时可另行规定（原表无 50 mm 档与厚度分档）。
#[cfg(test)]
pub fn recommended_straight_flange_mm(
    head_type: &str,
    diameter_mm: f64,
    _thickness_mm: f64,
) -> f64 {
    match head_type.trim().to_ascii_uppercase().as_str() {
        "SDH" | "HHA" | "SPHERICAL" => 0.0,
        _ => {
            if diameter_mm <= 2000.0 {
                25.0
            } else {
                40.0
            }
        }
    }
}

#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EhaRefRow {
    pub dn: f64,
    pub hi_mm: f64,
    pub default_h2_mm: f64,
    pub inner_area_m2: f64,
    pub inner_volume_m3: f64,
}

/// GB/T 25198-2023 2:1 EHA 椭圆封头标准公称直径参考表（DN300~DN5000，共 29 档）。
#[cfg(test)]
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

/// NB/T 47065.5-2018 刚性环支座（A 型轻型 / B 型重型，表 3/表 4 全 38 档 DN600~DN8000）。
pub fn ring_support_dims(series: &str, di_mm: f64) -> RingSupportDims {
    let is_b = series.trim().eq_ignore_ascii_case("B");
    // (dn, ring_w, H, delta_c, ear_count, bolt_m, mass_kg)，NB/T 47065.5-2018 表 3/表 4 全 38 档（DN600~8000 每 200 一档）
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
            (3400.0, 330.0, 840.0, 44.0, 4, 36, 3830.0),
            (3600.0, 350.0, 870.0, 46.0, 4, 42, 4435.0),
            (3800.0, 370.0, 900.0, 48.0, 4, 42, 5137.0),
            (4000.0, 390.0, 950.0, 50.0, 4, 42, 5906.0),
            (4200.0, 370.0, 620.0, 36.0, 8, 42, 4565.0),
            (4400.0, 380.0, 630.0, 36.0, 8, 42, 4838.0),
            (4600.0, 390.0, 640.0, 38.0, 8, 42, 5394.0),
            (4800.0, 400.0, 650.0, 40.0, 8, 42, 5989.0),
            (5000.0, 410.0, 660.0, 42.0, 8, 42, 6625.0),
            (5200.0, 415.0, 680.0, 42.0, 8, 42, 6938.0),
            (5400.0, 425.0, 700.0, 46.0, 8, 42, 8007.0),
            (5600.0, 430.0, 730.0, 48.0, 8, 42, 8755.0),
            (5800.0, 440.0, 760.0, 50.0, 8, 42, 9637.0),
            (6000.0, 450.0, 790.0, 52.0, 8, 48, 10649.0),
            (6200.0, 460.0, 820.0, 54.0, 8, 48, 11673.0),
            (6400.0, 470.0, 840.0, 56.0, 8, 48, 12694.0),
            (6600.0, 480.0, 870.0, 58.0, 8, 48, 13819.0),
            (6800.0, 490.0, 900.0, 60.0, 8, 48, 15013.0),
            (7000.0, 500.0, 930.0, 64.0, 8, 56, 16960.0),
            (7200.0, 510.0, 970.0, 68.0, 8, 56, 18896.0),
            (7400.0, 520.0, 1010.0, 70.0, 8, 56, 20407.0),
            (7600.0, 530.0, 1040.0, 72.0, 8, 64, 22060.0),
            (7800.0, 540.0, 1070.0, 74.0, 8, 64, 23669.0),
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
            (3400.0, 280.0, 670.0, 42.0, 4, 36, 2888.0),
            (3600.0, 300.0, 720.0, 44.0, 4, 36, 3423.0),
            (3800.0, 320.0, 740.0, 46.0, 4, 36, 3976.0),
            (4000.0, 335.0, 820.0, 48.0, 4, 42, 4636.0),
            (4200.0, 275.0, 570.0, 34.0, 8, 36, 3093.0),
            (4400.0, 280.0, 580.0, 34.0, 8, 36, 3255.0),
            (4600.0, 285.0, 590.0, 36.0, 8, 36, 3616.0),
            (4800.0, 290.0, 600.0, 38.0, 8, 36, 3999.0),
            (5000.0, 300.0, 620.0, 40.0, 8, 42, 4539.0),
            (5200.0, 310.0, 630.0, 42.0, 8, 42, 5055.0),
            (5400.0, 320.0, 640.0, 44.0, 8, 42, 5609.0),
            (5600.0, 330.0, 660.0, 46.0, 8, 42, 6233.0),
            (5800.0, 340.0, 680.0, 48.0, 8, 42, 6896.0),
            (6000.0, 350.0, 700.0, 48.0, 8, 42, 7313.0),
            (6200.0, 360.0, 720.0, 50.0, 8, 42, 8069.0),
            (6400.0, 370.0, 740.0, 52.0, 8, 42, 8861.0),
            (6600.0, 380.0, 760.0, 54.0, 8, 42, 9707.0),
            (6800.0, 390.0, 780.0, 56.0, 8, 42, 10595.0),
            (7000.0, 400.0, 800.0, 58.0, 8, 42, 11582.0),
            (7200.0, 410.0, 820.0, 60.0, 8, 42, 12582.0),
            (7400.0, 420.0, 840.0, 62.0, 8, 42, 13632.0),
            (7600.0, 430.0, 860.0, 64.0, 8, 42, 14745.0),
            (7800.0, 440.0, 880.0, 66.0, 8, 42, 15916.0),
            (8000.0, 450.0, 900.0, 68.0, 8, 42, 17140.0),
        ]
    };
    // 精确匹配标准档位；非标准中间直径取最接近档位（不再一律向上取档）。
    let hit = table
        .iter()
        .min_by(|a, b| (a.0 - di_mm).abs().total_cmp(&(b.0 - di_mm).abs()))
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
    /// 型式代号："AXA"（图 10.0.1-1 封端挡板）/ "AXB"（图 10.0.1-2 十字筋+环挡板）/ "AXC"（图 10.0.1-3 井字筋+环挡板）
    pub series: &'static str,
    /// 原书规格代号："AXA-1" ~ "AXC-12"
    pub spec_code: &'static str,
    pub load_ton: f64,
    /// 管轴外径 D0（mm）
    pub pipe_od_mm: f64,
    /// 管轴壁厚 S（mm）
    pub pipe_thk_mm: f64,
    /// 管轴工作伸出长度 L（mm）
    pub length_l_mm: f64,
    /// 挡板外径 D2（mm）
    pub end_plate_od_mm: f64,
    /// 挡板厚度 S2（mm）
    pub end_plate_thk_mm: f64,
    /// 垫板外径 D1（mm）
    pub pad_od_mm: f64,
    /// 垫板参考厚度 S1（mm，标准表 10.0.4 覆盖 6~20 mm）
    pub pad_thk_mm: f64,
    /// AXC 型管内井字筋板间距 T（mm，AXA/AXB 为 0）
    pub rib_pitch_t_mm: f64,
}

/// HG/T 21574-2018 表 10.0.2 AXA/AXB/AXC 轴式吊耳原书尺寸系列（10t ~ 300t 共 12 档）。
pub fn ax_trunnion_lug_dims(load_ton: f64) -> TrunnionLugDims {
    // (series, spec_code, load_ton, D0, S, L, D2, S2, D1, S1_default, T)
    type Row = (
        &'static str,
        &'static str,
        f64,
        f64,
        f64,
        f64,
        f64,
        f64,
        f64,
        f64,
        f64,
    );
    const TABLE: &[Row] = &[
        ("AXA", "AXA-1", 10.0, 159.0, 12.0, 120.0, 260.0, 16.0, 310.0, 10.0, 0.0),
        ("AXA", "AXA-2", 12.5, 194.0, 12.0, 130.0, 300.0, 18.0, 370.0, 10.0, 0.0),
        ("AXA", "AXA-3", 17.5, 219.0, 14.0, 140.0, 320.0, 20.0, 410.0, 12.0, 0.0),
        ("AXA", "AXA-4", 30.0, 273.0, 16.0, 150.0, 400.0, 20.0, 510.0, 12.0, 0.0),
        ("AXB", "AXB-5", 45.0, 325.0, 16.0, 160.0, 450.0, 22.0, 580.0, 14.0, 0.0),
        ("AXB", "AXB-6", 60.0, 377.0, 18.0, 180.0, 530.0, 24.0, 680.0, 14.0, 0.0),
        ("AXC", "AXC-7", 75.0, 426.0, 18.0, 200.0, 570.0, 24.0, 760.0, 16.0, 150.0),
        ("AXC", "AXC-8", 85.0, 480.0, 18.0, 220.0, 650.0, 24.0, 840.0, 16.0, 160.0),
        ("AXC", "AXC-9", 130.0, 630.0, 18.0, 250.0, 800.0, 24.0, 1000.0, 18.0, 210.0),
        ("AXC", "AXC-10", 160.0, 720.0, 18.0, 250.0, 900.0, 24.0, 1200.0, 18.0, 240.0),
        ("AXC", "AXC-11", 260.0, 832.0, 20.0, 250.0, 1000.0, 26.0, 1400.0, 20.0, 260.0),
        ("AXC", "AXC-12", 300.0, 948.0, 24.0, 300.0, 1200.0, 32.0, 1800.0, 20.0, 300.0),
    ];
    let hit = TABLE
        .iter()
        .find(|r| r.2 >= load_ton - 1e-6)
        .unwrap_or_else(|| TABLE.last().unwrap());
    TrunnionLugDims {
        series: hit.0,
        spec_code: hit.1,
        load_ton: hit.2,
        pipe_od_mm: hit.3,
        pipe_thk_mm: hit.4,
        length_l_mm: hit.5,
        end_plate_od_mm: hit.6,
        end_plate_thk_mm: hit.7,
        pad_od_mm: hit.8,
        pad_thk_mm: hit.9,
        rib_pitch_t_mm: hit.10,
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

        assert_eq!(recommended_straight_flange_mm("EHA", 1200.0, 12.0), 25.0);
        assert_eq!(recommended_straight_flange_mm("EHA", 1200.0, 30.0), 25.0);
        assert_eq!(recommended_straight_flange_mm("EHA", 2400.0, 24.0), 40.0);
        assert_eq!(recommended_straight_flange_mm("EHA", 2400.0, 46.0), 40.0);
        assert_eq!(recommended_straight_flange_mm("SDH", 1600.0, 16.0), 0.0);
        assert_eq!(recommended_straight_flange_mm("HHA", 2400.0, 20.0), 0.0);
        let eha = eha_ref_row(2400.0).unwrap();
        assert_eq!(eha.hi_mm, 600.0);
        assert!(eha.inner_volume_m3 > 1.9);

        let rr = ring_support_dims("A", 2000.0);
        assert_eq!(rr.ear_count, 4);
        assert_eq!(rr.mass_kg, 821.0);

        let ax = ax_trunnion_lug_dims(10.0);
        assert_eq!(ax.spec_code, "AXA-1");
        assert_eq!(ax.pipe_od_mm, 159.0);
        assert_eq!(ax.length_l_mm, 120.0);
        assert_eq!(ax.end_plate_od_mm, 260.0);
        assert_eq!(ax.pad_od_mm, 310.0);
        let ax6 = ax_trunnion_lug_dims(60.0);
        assert_eq!(ax6.spec_code, "AXB-6");
        assert_eq!(ax6.pipe_od_mm, 377.0);
        assert_eq!(ax6.end_plate_od_mm, 530.0);
        let ax12 = ax_trunnion_lug_dims(300.0);
        assert_eq!(ax12.spec_code, "AXC-12");
        assert_eq!(ax12.rib_pitch_t_mm, 300.0);
    }
}
