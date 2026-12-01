//! 材质与国标/行标标准件尺寸表（GB/T 17395、HG/T 20592、HG/T 20615、
//! HG/T 21518~21524、NB/T 47021、NB/T 47065.3、HG/T 21574）。

use crate::craft::plugin::types::PluginError;
use crate::error::invalid;

/// 图号牌号 → 宿主内置材质名。
/// 几何与 BOM 用牌号（如 Q345R、Q345R+S30408），宿主赋材用内置名（Steel / Stainless Steel / Titanium）。
pub fn host_material(grade: &str) -> Result<&'static str, PluginError> {
    let g = grade.trim().to_ascii_uppercase().replace(' ', "");
    if g.is_empty() {
        return Err(invalid(
            "material",
            "材质不能为空；请选择 Q345R / Q245R / Q235B / 20 / Q355D / 16MnDR / S30408 / S31603 / Q345R+S30408 / TA2 等牌号",
        ));
    }
    // 复合板（如 Q345R+S30408 / Q245R+S31603）外表面或复层按不锈钢渲染
    if g.contains('+') {
        if g.contains("S304") || g.contains("S316") || g.contains("304") || g.contains("316") {
            return Ok("Stainless Steel");
        }
        if g.contains("TA1") || g.contains("TA2") {
            return Ok("Titanium");
        }
        return Ok("Steel");
    }
    let host = match g.as_str() {
        "Q235B" | "Q245R" | "Q345R" | "Q355B" | "Q355D" | "16MNR" | "16MNDR" | "20" | "20#"
        | "20G" | "15CRMOR" | "14CR1MOR" => "Steel",
        "S30408" | "S30403" | "S31603" | "S32168" | "06CR19NI10" | "022CR17NI12MO2" => {
            "Stainless Steel"
        }
        "TA2" | "TA1" => "Titanium",
        other => {
            return Err(invalid(
                "material",
                format!("暂不支持材质 {other}；支持 Q345R/Q245R/Q235B/20/Q355D/16MnDR/S30408/S31603/复合板/TA2"),
            ))
        }
    };
    Ok(host)
}

/// 常用牌号理论密度（kg/m³），用于面板工程属性概算展示。
pub fn density_kg_m3(grade: &str) -> f64 {
    let g = grade.trim().to_ascii_uppercase();
    if g.contains('+') {
        // 碳钢基层 + 不锈钢复层综合密度
        return 7870.0;
    }
    match g.as_str() {
        "S30408" | "S30403" | "S31603" | "S32168" | "06CR19NI10" | "022CR17NI12MO2" => 7930.0,
        "TA2" | "TA1" => 4510.0,
        _ => 7850.0,
    }
}

/// 接管外径：GB/T 17395 / HG/T 20592 的 A（英制）与 B（公制）系列，覆盖 DN15 ~ DN800。
pub fn pipe_od(dn: f64, series: &str) -> Option<f64> {
    const A: &[(f64, f64)] = &[
        (15.0, 21.3),
        (20.0, 26.9),
        (25.0, 33.7),
        (32.0, 42.4),
        (40.0, 48.3),
        (50.0, 60.3),
        (65.0, 76.1),
        (80.0, 88.9),
        (100.0, 114.3),
        (125.0, 139.7),
        (150.0, 168.3),
        (200.0, 219.1),
        (250.0, 273.0),
        (300.0, 323.9),
        (350.0, 355.6),
        (400.0, 406.4),
        (450.0, 457.0),
        (500.0, 508.0),
        (600.0, 610.0),
        (700.0, 711.0),
        (800.0, 813.0),
    ];
    const B: &[(f64, f64)] = &[
        (15.0, 18.0),
        (20.0, 25.0),
        (25.0, 32.0),
        (32.0, 38.0),
        (40.0, 45.0),
        (50.0, 57.0),
        (65.0, 76.0),
        (80.0, 89.0),
        (100.0, 108.0),
        (125.0, 133.0),
        (150.0, 159.0),
        (200.0, 219.0),
        (250.0, 273.0),
        (300.0, 325.0),
        (350.0, 377.0),
        (400.0, 426.0),
        (450.0, 480.0),
        (500.0, 530.0),
        (600.0, 630.0),
        (700.0, 720.0),
        (800.0, 820.0),
    ];
    let table = if series.eq_ignore_ascii_case("B") {
        B
    } else {
        A
    };
    table
        .iter()
        .find(|(d, _)| (*d - dn).abs() < 1e-9)
        .map(|(_, od)| *od)
}

/// 标准法兰外径与法兰盘厚度（mm），覆盖 HG/T 20592-2009（PN）与 HG/T 20615-2009（Class）。
#[derive(Debug, Clone, Copy)]
pub struct FlangeDims {
    pub od_mm: f64,
    pub thickness_mm: f64,
    pub rf_od_mm: f64,
}

/// 根据法兰标准、压力等级与 DN 查标准法兰外径与盘厚；
/// 精确命中常用档位，未命中时按比例安全估算（不阻断建模）。
pub fn flange_dims(standard: &str, rating: &str, dn: f64, pipe_od_mm: f64) -> FlangeDims {
    let std_u = standard.to_ascii_uppercase();
    let rat_u = rating.to_ascii_uppercase().replace(' ', "");
    let is_class = std_u.contains("20615") || rat_u.contains("CLASS") || rat_u.contains("CL");

    if is_class {
        // HG/T 20615-2009 美标体系：Class 150 / 300 / 600 / 1500
        let table: &[(f64, f64, f64)] = if rat_u.contains("1500") {
            &[
                (15.0, 120.0, 22.3),
                (20.0, 130.0, 25.4),
                (25.0, 150.0, 28.6),
                (40.0, 180.0, 31.8),
                (50.0, 215.0, 38.1),
                (80.0, 265.0, 47.7),
                (100.0, 310.0, 54.0),
                (150.0, 395.0, 82.6),
                (200.0, 485.0, 92.1),
                (250.0, 585.0, 108.0),
                (300.0, 675.0, 123.9),
                (400.0, 825.0, 146.1),
                (500.0, 985.0, 177.8),
                (600.0, 1170.0, 203.2),
            ]
        } else if rat_u.contains("600") {
            &[
                (15.0, 95.0, 14.3),
                (20.0, 115.0, 15.9),
                (25.0, 125.0, 17.5),
                (40.0, 155.0, 22.3),
                (50.0, 165.0, 25.4),
                (80.0, 210.0, 31.8),
                (100.0, 275.0, 38.1),
                (150.0, 355.0, 47.7),
                (200.0, 420.0, 55.6),
                (250.0, 510.0, 63.5),
                (300.0, 560.0, 66.7),
                (400.0, 685.0, 76.2),
                (500.0, 815.0, 88.9),
                (600.0, 940.0, 101.6),
            ]
        } else if rat_u.contains("300") {
            &[
                (15.0, 95.0, 14.3),
                (20.0, 115.0, 15.9),
                (25.0, 125.0, 17.5),
                (40.0, 155.0, 20.7),
                (50.0, 165.0, 22.3),
                (80.0, 210.0, 28.6),
                (100.0, 255.0, 31.8),
                (150.0, 320.0, 36.6),
                (200.0, 380.0, 41.3),
                (250.0, 445.0, 47.7),
                (300.0, 520.0, 50.8),
                (400.0, 650.0, 57.2),
                (500.0, 775.0, 63.5),
                (600.0, 915.0, 69.9),
            ]
        } else {
            // Class 150
            &[
                (15.0, 90.0, 11.2),
                (20.0, 100.0, 12.7),
                (25.0, 110.0, 14.3),
                (40.0, 125.0, 17.5),
                (50.0, 150.0, 19.1),
                (80.0, 190.0, 23.9),
                (100.0, 230.0, 23.9),
                (150.0, 280.0, 25.4),
                (200.0, 345.0, 28.6),
                (250.0, 405.0, 30.2),
                (300.0, 485.0, 31.8),
                (350.0, 535.0, 35.0),
                (400.0, 595.0, 36.6),
                (450.0, 635.0, 39.7),
                (500.0, 700.0, 42.9),
                (600.0, 815.0, 47.7),
            ]
        };
        if let Some(&(_, od, thk)) = table.iter().find(|(d, _, _)| (*d - dn).abs() < 1e-6) {
            return FlangeDims {
                od_mm: od,
                thickness_mm: thk,
                rf_od_mm: (pipe_od_mm + (od - pipe_od_mm) * 0.45).min(od - 10.0),
            };
        }
    } else {
        // HG/T 20592-2009 欧标体系：PN16 / PN25 / PN40
        let table: &[(f64, f64, f64)] = if rat_u.contains("40") {
            &[
                (15.0, 95.0, 16.0),
                (20.0, 105.0, 18.0),
                (25.0, 115.0, 18.0),
                (40.0, 150.0, 18.0),
                (50.0, 165.0, 20.0),
                (80.0, 200.0, 24.0),
                (100.0, 235.0, 24.0),
                (150.0, 300.0, 28.0),
                (200.0, 375.0, 34.0),
                (250.0, 450.0, 38.0),
                (300.0, 515.0, 42.0),
                (400.0, 660.0, 50.0),
                (500.0, 755.0, 57.0),
                (600.0, 890.0, 60.0),
            ]
        } else {
            // PN16 / PN10 / PN6 常用外径
            &[
                (15.0, 95.0, 14.0),
                (20.0, 105.0, 16.0),
                (25.0, 115.0, 16.0),
                (32.0, 140.0, 18.0),
                (40.0, 150.0, 18.0),
                (50.0, 165.0, 18.0),
                (65.0, 185.0, 18.0),
                (80.0, 200.0, 20.0),
                (100.0, 220.0, 20.0),
                (125.0, 250.0, 22.0),
                (150.0, 285.0, 22.0),
                (200.0, 340.0, 24.0),
                (250.0, 405.0, 26.0),
                (300.0, 460.0, 28.0),
                (350.0, 520.0, 30.0),
                (400.0, 580.0, 32.0),
                (450.0, 640.0, 34.0),
                (500.0, 715.0, 36.0),
                (600.0, 840.0, 40.0),
                (700.0, 910.0, 42.0),
                (800.0, 1025.0, 44.0),
            ]
        };
        if let Some(&(_, od, thk)) = table.iter().find(|(d, _, _)| (*d - dn).abs() < 1e-6) {
            return FlangeDims {
                od_mm: od,
                thickness_mm: thk,
                rf_od_mm: (pipe_od_mm + (od - pipe_od_mm) * 0.45).min(od - 10.0),
            };
        }
    }

    // 兜底估算（非常规 DN）
    let od = (pipe_od_mm + (pipe_od_mm * 0.25).clamp(70.0, 220.0)).round();
    let thk = (16.0 + dn * 0.04).clamp(16.0, 60.0).round();
    FlangeDims {
        od_mm: od,
        thickness_mm: thk,
        rf_od_mm: pipe_od_mm + 30.0,
    }
}

/// NB/T 47065.3-2018 耳式支座典型尺寸表（B1~B8 / C1~C7）。
#[derive(Debug, Clone, Copy)]
pub struct EarLugDims {
    pub base_width_mm: f64, // 底板宽（切向）
    pub base_depth_mm: f64, // 底板深（径向伸出）
    pub base_thk_mm: f64,   // 底板厚
    pub height_mm: f64,     // 筋板高度（轴向）
    pub web_thk_mm: f64,    // 筋板厚度
    pub pad_thk_mm: f64,    // 垫板厚度
}

pub fn ear_lug_dims(model: &str) -> EarLugDims {
    let m = model.trim().to_ascii_uppercase();
    // 提取型号数字（如 B6 / B7-I / B8-1 / C7-I）
    let level: u32 = m
        .chars()
        .skip(1)
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .unwrap_or(5);
    let is_c = m.starts_with('C');
    let base = match level {
        1 => EarLugDims {
            base_width_mm: 110.0,
            base_depth_mm: 100.0,
            base_thk_mm: 10.0,
            height_mm: 160.0,
            web_thk_mm: 8.0,
            pad_thk_mm: 8.0,
        },
        2 => EarLugDims {
            base_width_mm: 140.0,
            base_depth_mm: 115.0,
            base_thk_mm: 12.0,
            height_mm: 200.0,
            web_thk_mm: 10.0,
            pad_thk_mm: 10.0,
        },
        3 => EarLugDims {
            base_width_mm: 170.0,
            base_depth_mm: 135.0,
            base_thk_mm: 14.0,
            height_mm: 240.0,
            web_thk_mm: 10.0,
            pad_thk_mm: 10.0,
        },
        4 => EarLugDims {
            base_width_mm: 200.0,
            base_depth_mm: 155.0,
            base_thk_mm: 16.0,
            height_mm: 280.0,
            web_thk_mm: 12.0,
            pad_thk_mm: 12.0,
        },
        5 => EarLugDims {
            base_width_mm: 230.0,
            base_depth_mm: 175.0,
            base_thk_mm: 18.0,
            height_mm: 320.0,
            web_thk_mm: 14.0,
            pad_thk_mm: 12.0,
        },
        6 => EarLugDims {
            base_width_mm: 270.0,
            base_depth_mm: 200.0,
            base_thk_mm: 20.0,
            height_mm: 360.0,
            web_thk_mm: 16.0,
            pad_thk_mm: 14.0,
        },
        7 => EarLugDims {
            base_width_mm: 310.0,
            base_depth_mm: 230.0,
            base_thk_mm: 24.0,
            height_mm: 420.0,
            web_thk_mm: 18.0,
            pad_thk_mm: 16.0,
        },
        _ => EarLugDims {
            base_width_mm: 360.0,
            base_depth_mm: 260.0,
            base_thk_mm: 28.0,
            height_mm: 480.0,
            web_thk_mm: 20.0,
            pad_thk_mm: 18.0,
        },
    };
    if is_c {
        // C 型（带保温层加长伸出）
        EarLugDims {
            base_depth_mm: base.base_depth_mm + 80.0,
            ..base
        }
    } else {
        base
    }
}

/// HG/T 21574-2018 吊耳（SP 板式 / TPB 顶板式）典型尺寸。
#[derive(Debug, Clone, Copy)]
pub struct LiftingLugDims {
    pub width_mm: f64,
    pub height_mm: f64,
    pub thickness_mm: f64,
    pub hole_dia_mm: f64,
}

pub fn lifting_lug_dims(load_ton: f64) -> LiftingLugDims {
    if load_ton <= 2.0 {
        LiftingLugDims {
            width_mm: 140.0,
            height_mm: 140.0,
            thickness_mm: 16.0,
            hole_dia_mm: 32.0,
        }
    } else if load_ton <= 5.0 {
        LiftingLugDims {
            width_mm: 180.0,
            height_mm: 180.0,
            thickness_mm: 20.0,
            hole_dia_mm: 42.0,
        }
    } else if load_ton <= 10.0 {
        LiftingLugDims {
            width_mm: 240.0,
            height_mm: 220.0,
            thickness_mm: 28.0,
            hole_dia_mm: 56.0,
        }
    } else if load_ton <= 20.0 {
        LiftingLugDims {
            width_mm: 300.0,
            height_mm: 280.0,
            thickness_mm: 36.0,
            hole_dia_mm: 72.0,
        }
    } else {
        LiftingLugDims {
            width_mm: 380.0,
            height_mm: 340.0,
            thickness_mm: 48.0,
            hole_dia_mm: 90.0,
        }
    }
}
