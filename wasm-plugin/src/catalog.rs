//! 材质与国标/行标精确尺寸表：
//! - GB/T 17395 / HG/T 20592 接管外径 A/B 系列（DN15~800）
//! - HG/T 20592-2009（PN16/40）与 HG/T 20615-2009（Class 150/300/600/1500）法兰尺寸（含螺栓孔、RF 突面、焊颈高）
//! - HG/T 21518~21524-2014 / NB/T 47021-2012 标准人孔尺寸表
//! - NB/T 11025-2022 补强圈 D1/D2 标准表
//! - NB/T 47065.1-2018 卧式鞍座 A/BI/BII 典型尺寸表
//! - NB/T 47065.3-2018 立式耳式支座 B1~B8 / C1~C7 尺寸表
//! - HG/T 21574-2018 吊耳 SP / TPB 尺寸表

use crate::craft::plugin::types::PluginError;
use crate::error::invalid;

/// 图号牌号 → 宿主内置材质名。
pub fn host_material(grade: &str) -> Result<&'static str, PluginError> {
    let g = grade.trim().to_ascii_uppercase().replace(' ', "");
    if g.is_empty() {
        return Err(invalid(
            "material",
            "材质不能为空；请选择 Q345R / Q245R / Q235B / 20 / Q355D / 16MnDR / S30408 / S31603 / Q345R+S30408 / TA2 等牌号",
        ));
    }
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

/// 常用牌号理论密度（kg/m³）。
pub fn density_kg_m3(grade: &str) -> f64 {
    let g = grade.trim().to_ascii_uppercase();
    if g.contains('+') {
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
        (15.0, 21.3), (20.0, 26.9), (25.0, 33.7), (32.0, 42.4), (40.0, 48.3),
        (50.0, 60.3), (65.0, 76.1), (80.0, 88.9), (100.0, 114.3), (125.0, 139.7),
        (150.0, 168.3), (200.0, 219.1), (250.0, 273.0), (300.0, 323.9),
        (350.0, 355.6), (400.0, 406.4), (450.0, 457.0), (500.0, 508.0),
        (600.0, 610.0), (700.0, 711.0), (800.0, 813.0),
    ];
    const B: &[(f64, f64)] = &[
        (15.0, 18.0), (20.0, 25.0), (25.0, 32.0), (32.0, 38.0), (40.0, 45.0),
        (50.0, 57.0), (65.0, 76.0), (80.0, 89.0), (100.0, 108.0), (125.0, 133.0),
        (150.0, 159.0), (200.0, 219.0), (250.0, 273.0), (300.0, 325.0),
        (350.0, 377.0), (400.0, 426.0), (450.0, 480.0), (500.0, 530.0),
        (600.0, 630.0), (700.0, 720.0), (800.0, 820.0),
    ];
    let table = if series.eq_ignore_ascii_case("B") { B } else { A };
    table.iter().find(|(d, _)| (*d - dn).abs() < 1e-9).map(|(_, od)| *od)
}

/// 接管外径 → 公称直径的反查（人工建模收编用）：按容差 ±1.5 mm 匹配，
/// 先 A 系列后 B 系列；两者都未命中返回 None，由调用方要求人工补填 DN。
pub fn dn_from_pipe_od(od_mm: f64) -> Option<(f64, &'static str)> {
    const A: &[(f64, f64)] = &[
        (15.0, 21.3), (20.0, 26.9), (25.0, 33.7), (32.0, 42.4), (40.0, 48.3),
        (50.0, 60.3), (65.0, 76.1), (80.0, 88.9), (100.0, 114.3), (125.0, 139.7),
        (150.0, 168.3), (200.0, 219.1), (250.0, 273.0), (300.0, 323.9),
        (350.0, 355.6), (400.0, 406.4), (450.0, 457.0), (500.0, 508.0),
        (600.0, 610.0), (700.0, 711.0), (800.0, 813.0),
    ];
    const B: &[(f64, f64)] = &[
        (15.0, 18.0), (20.0, 25.0), (25.0, 32.0), (32.0, 38.0), (40.0, 45.0),
        (50.0, 57.0), (65.0, 76.0), (80.0, 89.0), (100.0, 108.0), (125.0, 133.0),
        (150.0, 159.0), (200.0, 219.0), (250.0, 273.0), (300.0, 325.0),
        (350.0, 377.0), (400.0, 426.0), (450.0, 480.0), (500.0, 530.0),
        (600.0, 630.0), (700.0, 720.0), (800.0, 820.0),
    ];
    for (series, table) in [("A", A), ("B", B)] {
        if let Some((dn, _od)) = table.iter().find(|(_, od)| (*od - od_mm).abs() <= 1.5) {
            return Some((*dn, series));
        }
    }
    None
}

/// 标准法兰完整几何参数（mm）。
#[derive(Debug, Clone, Copy)]
pub struct FlangeDims {
    pub od_mm: f64,
    pub thickness_mm: f64,
    pub rf_od_mm: f64,
    pub rf_height_mm: f64,
    pub bolt_circle_mm: f64,
    pub bolt_hole_mm: f64,
    pub bolt_count: u32,
    pub hub_od_mm: f64,
    pub hub_height_mm: f64,
}

/// 根据法兰标准、压力等级与 DN 查标准法兰尺寸（HG/T 20592-2009 / HG/T 20615-2009）。
pub fn flange_dims(standard: &str, rating: &str, dn: f64, pipe_od_mm: f64) -> FlangeDims {
    let std_u = standard.to_ascii_uppercase();
    let rat_u = rating.to_ascii_uppercase().replace(' ', "");
    let is_class = std_u.contains("20615") || rat_u.contains("CLASS") || rat_u.contains("CL");

    // (dn, D, C, K, d_hole, n_bolts, rf_h)
    let hit: Option<(f64, f64, f64, f64, u32, f64)> = if is_class {
        let table: &[(f64, f64, f64, f64, f64, u32, f64)] = if rat_u.contains("1500") {
            &[
                (15.0, 120.0, 22.3, 82.6, 22.0, 4, 6.4),
                (20.0, 130.0, 25.4, 88.9, 22.0, 4, 6.4),
                (25.0, 150.0, 28.6, 101.6, 26.0, 4, 6.4),
                (40.0, 180.0, 31.8, 123.8, 29.0, 4, 6.4),
                (50.0, 215.0, 38.1, 165.1, 26.0, 8, 6.4),
                (80.0, 265.0, 47.7, 203.2, 32.0, 8, 6.4),
                (100.0, 310.0, 54.0, 241.3, 35.0, 8, 6.4),
                (150.0, 395.0, 82.6, 317.5, 38.0, 12, 6.4),
                (200.0, 485.0, 92.1, 393.7, 45.0, 12, 6.4),
                (250.0, 585.0, 108.0, 482.6, 51.0, 12, 6.4),
                (300.0, 675.0, 123.9, 571.5, 54.0, 16, 6.4),
                (400.0, 825.0, 146.1, 704.8, 67.0, 16, 6.4),
                (500.0, 985.0, 177.8, 831.8, 79.0, 16, 6.4),
                (600.0, 1170.0, 203.2, 990.6, 92.0, 16, 6.4),
            ]
        } else if rat_u.contains("600") {
            &[
                (15.0, 95.0, 14.3, 66.7, 16.0, 4, 6.4),
                (20.0, 115.0, 15.9, 82.6, 19.0, 4, 6.4),
                (25.0, 125.0, 17.5, 88.9, 19.0, 4, 6.4),
                (40.0, 155.0, 22.3, 114.3, 22.0, 4, 6.4),
                (50.0, 165.0, 25.4, 127.0, 19.0, 8, 6.4),
                (80.0, 210.0, 31.8, 168.3, 22.0, 8, 6.4),
                (100.0, 275.0, 38.1, 215.9, 26.0, 8, 6.4),
                (150.0, 355.0, 47.7, 292.1, 29.0, 12, 6.4),
                (200.0, 420.0, 55.6, 349.2, 32.0, 12, 6.4),
                (250.0, 510.0, 63.5, 431.8, 35.0, 16, 6.4),
                (300.0, 560.0, 66.7, 489.0, 35.0, 20, 6.4),
                (400.0, 685.0, 76.2, 603.2, 41.0, 20, 6.4),
                (500.0, 815.0, 88.9, 723.9, 45.0, 24, 6.4),
                (600.0, 940.0, 101.6, 838.2, 51.0, 24, 6.4),
            ]
        } else if rat_u.contains("300") {
            &[
                (15.0, 95.0, 14.3, 66.7, 16.0, 4, 2.0),
                (20.0, 115.0, 15.9, 82.6, 19.0, 4, 2.0),
                (25.0, 125.0, 17.5, 88.9, 19.0, 4, 2.0),
                (40.0, 155.0, 20.7, 114.3, 22.0, 4, 2.0),
                (50.0, 165.0, 22.3, 127.0, 19.0, 8, 2.0),
                (80.0, 210.0, 28.6, 168.3, 22.0, 8, 2.0),
                (100.0, 255.0, 31.8, 200.0, 22.0, 8, 2.0),
                (150.0, 320.0, 36.6, 269.9, 22.0, 12, 2.0),
                (200.0, 380.0, 41.3, 330.2, 26.0, 12, 2.0),
                (250.0, 445.0, 47.7, 387.4, 29.0, 16, 2.0),
                (300.0, 520.0, 50.8, 450.8, 32.0, 16, 2.0),
                (400.0, 650.0, 57.2, 571.5, 35.0, 20, 2.0),
                (500.0, 775.0, 63.5, 685.8, 35.0, 24, 2.0),
                (600.0, 915.0, 69.9, 812.8, 41.0, 24, 2.0),
            ]
        } else {
            &[
                (15.0, 90.0, 11.2, 60.3, 16.0, 4, 2.0),
                (20.0, 100.0, 12.7, 69.9, 16.0, 4, 2.0),
                (25.0, 110.0, 14.3, 79.4, 16.0, 4, 2.0),
                (40.0, 125.0, 17.5, 98.4, 16.0, 4, 2.0),
                (50.0, 150.0, 19.1, 120.7, 19.0, 4, 2.0),
                (80.0, 190.0, 23.9, 152.4, 19.0, 4, 2.0),
                (100.0, 230.0, 23.9, 190.5, 19.0, 8, 2.0),
                (150.0, 280.0, 25.4, 241.3, 22.0, 8, 2.0),
                (200.0, 345.0, 28.6, 298.5, 22.0, 8, 2.0),
                (250.0, 405.0, 30.2, 362.0, 26.0, 12, 2.0),
                (300.0, 485.0, 31.8, 431.8, 26.0, 12, 2.0),
                (350.0, 535.0, 35.0, 476.3, 29.0, 12, 2.0),
                (400.0, 595.0, 36.6, 539.8, 29.0, 16, 2.0),
                (450.0, 635.0, 39.7, 577.9, 32.0, 16, 2.0),
                (500.0, 700.0, 42.9, 635.0, 32.0, 20, 2.0),
                (600.0, 815.0, 47.7, 749.3, 35.0, 20, 2.0),
            ]
        };
        table
            .iter()
            .find(|row| (row.0 - dn).abs() < 1e-6)
            .map(|r| (r.1, r.2, r.3, r.4, r.5, r.6))
    } else {
        // HG/T 20592-2009 PN 系列（数值取自本机原件 p44~p46 表 8.2.3-3~4-5，
        // Vision OCR 逐行重建；DN15~600/400 为管口覆盖范围）。
        let table: &[(f64, f64, f64, f64, f64, u32, f64)] = if rat_u.contains("63") {
            // 表 8.2.3-5 PN63 带颈对焊钢制管法兰（DN10~400）
            &[
                (10.0, 100.0, 20.0, 70.0, 14.0, 4, 2.0),
                (15.0, 105.0, 20.0, 75.0, 14.0, 4, 2.0),
                (20.0, 130.0, 22.0, 90.0, 18.0, 4, 2.0),
                (25.0, 140.0, 24.0, 100.0, 18.0, 4, 2.0),
                (32.0, 155.0, 24.0, 110.0, 22.0, 4, 2.0),
                (40.0, 170.0, 26.0, 125.0, 22.0, 4, 2.0),
                (50.0, 180.0, 26.0, 135.0, 22.0, 4, 2.0),
                (65.0, 205.0, 26.0, 160.0, 22.0, 8, 2.0),
                (80.0, 215.0, 28.0, 170.0, 22.0, 8, 2.0),
                (100.0, 250.0, 30.0, 200.0, 26.0, 8, 2.0),
                (125.0, 295.0, 34.0, 240.0, 30.0, 8, 2.0),
                (150.0, 345.0, 36.0, 280.0, 33.0, 8, 2.0),
                (200.0, 415.0, 42.0, 345.0, 36.0, 12, 2.0),
                (250.0, 470.0, 45.0, 400.0, 36.0, 12, 2.0),
                (300.0, 530.0, 52.0, 460.0, 36.0, 16, 2.0),
                (350.0, 600.0, 56.0, 525.0, 39.0, 16, 2.0),
                (400.0, 670.0, 60.0, 585.0, 42.0, 16, 2.0),
            ]
        } else if rat_u.contains("40") {
            &[
                (15.0, 95.0, 16.0, 65.0, 14.0, 4, 2.0),
                (20.0, 105.0, 18.0, 75.0, 14.0, 4, 2.0),
                (25.0, 115.0, 18.0, 85.0, 14.0, 4, 2.0),
                (40.0, 150.0, 18.0, 110.0, 18.0, 4, 2.0),
                (50.0, 165.0, 20.0, 125.0, 18.0, 4, 2.0),
                (80.0, 200.0, 24.0, 160.0, 18.0, 8, 2.0),
                (100.0, 235.0, 24.0, 190.0, 22.0, 8, 2.0),
                (150.0, 300.0, 28.0, 250.0, 26.0, 8, 2.0),
                (200.0, 375.0, 34.0, 320.0, 30.0, 12, 2.0),
                (250.0, 450.0, 38.0, 385.0, 33.0, 12, 2.0),
                (300.0, 515.0, 42.0, 450.0, 33.0, 16, 2.0),
                (400.0, 660.0, 50.0, 585.0, 39.0, 16, 2.0),
                (500.0, 755.0, 57.0, 670.0, 42.0, 20, 2.0),
                (600.0, 890.0, 60.0, 795.0, 48.0, 20, 2.0),
            ]
        } else if rat_u.contains("25") {
            // 表 8.2.3-3 PN25 带颈对焊钢制管法兰（DN10~600）
            &[
                (10.0, 90.0, 16.0, 60.0, 14.0, 4, 2.0),
                (15.0, 95.0, 16.0, 65.0, 14.0, 4, 2.0),
                (20.0, 105.0, 18.0, 75.0, 14.0, 4, 2.0),
                (25.0, 115.0, 18.0, 85.0, 14.0, 4, 2.0),
                (32.0, 140.0, 18.0, 100.0, 18.0, 4, 2.0),
                (40.0, 150.0, 18.0, 110.0, 18.0, 4, 2.0),
                (50.0, 165.0, 20.0, 125.0, 18.0, 4, 2.0),
                (65.0, 185.0, 22.0, 145.0, 18.0, 8, 2.0),
                (80.0, 200.0, 24.0, 160.0, 18.0, 8, 2.0),
                (100.0, 235.0, 24.0, 190.0, 22.0, 8, 2.0),
                (125.0, 270.0, 26.0, 220.0, 26.0, 8, 2.0),
                (150.0, 300.0, 28.0, 250.0, 26.0, 8, 2.0),
                (200.0, 360.0, 30.0, 310.0, 26.0, 12, 2.0),
                (250.0, 425.0, 32.0, 370.0, 30.0, 12, 2.0),
                (300.0, 485.0, 34.0, 430.0, 30.0, 16, 2.0),
                (350.0, 555.0, 38.0, 490.0, 33.0, 16, 2.0),
                (400.0, 620.0, 40.0, 550.0, 36.0, 16, 2.0),
                (450.0, 670.0, 46.0, 600.0, 36.0, 20, 2.0),
                (500.0, 730.0, 48.0, 660.0, 36.0, 20, 2.0),
                (600.0, 845.0, 58.0, 770.0, 39.0, 20, 2.0),
            ]
        } else {
            &[
                (15.0, 95.0, 14.0, 65.0, 14.0, 4, 2.0),
                (20.0, 105.0, 16.0, 75.0, 14.0, 4, 2.0),
                (25.0, 115.0, 16.0, 85.0, 14.0, 4, 2.0),
                (32.0, 140.0, 18.0, 100.0, 18.0, 4, 2.0),
                (40.0, 150.0, 18.0, 110.0, 18.0, 4, 2.0),
                (50.0, 165.0, 18.0, 125.0, 18.0, 4, 2.0),
                (65.0, 185.0, 18.0, 145.0, 18.0, 4, 2.0),
                (80.0, 200.0, 20.0, 160.0, 18.0, 8, 2.0),
                (100.0, 220.0, 20.0, 180.0, 18.0, 8, 2.0),
                (125.0, 250.0, 22.0, 210.0, 18.0, 8, 2.0),
                (150.0, 285.0, 22.0, 240.0, 22.0, 8, 2.0),
                (200.0, 340.0, 24.0, 295.0, 22.0, 12, 2.0),
                (250.0, 405.0, 26.0, 355.0, 26.0, 12, 2.0),
                (300.0, 460.0, 28.0, 410.0, 26.0, 12, 2.0),
                (350.0, 520.0, 30.0, 470.0, 26.0, 16, 2.0),
                (400.0, 580.0, 32.0, 525.0, 30.0, 16, 2.0),
                (450.0, 640.0, 34.0, 585.0, 30.0, 20, 2.0),
                (500.0, 715.0, 36.0, 650.0, 33.0, 20, 2.0),
                (600.0, 840.0, 40.0, 770.0, 36.0, 20, 2.0),
                (700.0, 910.0, 42.0, 840.0, 36.0, 24, 2.0),
                (800.0, 1025.0, 44.0, 950.0, 39.0, 24, 2.0),
            ]
        };
        table
            .iter()
            .find(|row| (row.0 - dn).abs() < 1e-6)
            .map(|r| (r.1, r.2, r.3, r.4, r.5, r.6))
    };

    if let Some((od, thk, bc, bh, bn, rfh)) = hit {
        let rf_od = (bc - bh - 8.0).max(pipe_od_mm + 16.0);
        let hub_od = (pipe_od_mm + (rf_od - pipe_od_mm) * 0.45).min(rf_od - 4.0);
        let hub_h = (thk * 1.15).clamp(18.0, 75.0).round();
        FlangeDims {
            od_mm: od,
            thickness_mm: thk,
            rf_od_mm: rf_od,
            rf_height_mm: rfh,
            bolt_circle_mm: bc,
            bolt_hole_mm: bh,
            bolt_count: bn,
            hub_od_mm: hub_od,
            hub_height_mm: hub_h,
        }
    } else {
        let od = (pipe_od_mm + (pipe_od_mm * 0.25).clamp(70.0, 220.0)).round();
        let thk = (16.0 + dn * 0.04).clamp(16.0, 60.0).round();
        let bc = (pipe_od_mm + od) * 0.5;
        FlangeDims {
            od_mm: od,
            thickness_mm: thk,
            rf_od_mm: pipe_od_mm + (od - pipe_od_mm) * 0.35,
            rf_height_mm: 2.0,
            bolt_circle_mm: bc,
            bolt_hole_mm: 22.0,
            bolt_count: 8,
            hub_od_mm: pipe_od_mm + 18.0,
            hub_height_mm: 28.0,
        }
    }
}

/// HG/T 21518~21524-2014 / NB/T 47021-2012 标准人孔精确尺寸表。
#[derive(Debug, Clone, Copy)]
pub struct ManholeDims {
    pub pipe_od_mm: f64,
    pub flange_od_mm: f64,
    pub flange_thk_mm: f64,
    pub cover_thk_mm: f64,
    pub bolt_circle_mm: f64,
    pub bolt_hole_mm: f64,
    pub bolt_count: u32,
}

pub fn manhole_dims(standard: &str, dn: f64, rating: &str) -> ManholeDims {
    let std_u = standard.to_ascii_uppercase();
    // NB/T 47021-2012 甲型平焊容器法兰人孔（DN450/500/600 PN0.6/1.0/1.6）
    if std_u.contains("47021") {
        let (od, fd, ft, ct, bc, bh, bn) = if dn >= 580.0 {
            (616.0, 720.0, 32.0, 28.0, 675.0, 22.0, 20)
        } else if dn >= 480.0 {
            (516.0, 615.0, 28.0, 24.0, 570.0, 22.0, 16)
        } else {
            (466.0, 565.0, 26.0, 22.0, 520.0, 22.0, 16)
        };
        return ManholeDims {
            pipe_od_mm: od,
            flange_od_mm: fd,
            flange_thk_mm: ft,
            cover_thk_mm: ct,
            bolt_circle_mm: bc,
            bolt_hole_mm: bh,
            bolt_count: bn,
        };
    }
    // HG/T 21518~21524-2014 回转盖/垂直吊盖人孔（PN6 / PN10 / PN16 / PN25）
    let rat_u = rating.to_ascii_uppercase();
    let is_pn25 = rat_u.contains("25") || rat_u.contains("300");
    let is_pn6 = rat_u.contains("PN6") || rat_u.contains("0.6");
    let (od, fd, ft, ct, bc, bh, bn) = if dn >= 580.0 {
        if is_pn25 {
            (630.0, 770.0, 44.0, 38.0, 710.0, 30.0, 20)
        } else if is_pn6 {
            (630.0, 725.0, 28.0, 24.0, 680.0, 22.0, 20)
        } else {
            (630.0, 755.0, 36.0, 30.0, 700.0, 26.0, 20)
        }
    } else if dn >= 480.0 {
        if is_pn25 {
            (530.0, 660.0, 40.0, 34.0, 605.0, 26.0, 20)
        } else if is_pn6 {
            (530.0, 620.0, 26.0, 22.0, 575.0, 22.0, 16)
        } else {
            (530.0, 645.0, 34.0, 28.0, 595.0, 26.0, 16)
        }
    } else if is_pn25 {
        (480.0, 610.0, 38.0, 32.0, 555.0, 26.0, 16)
    } else {
        (480.0, 595.0, 32.0, 26.0, 545.0, 22.0, 16)
    };
    ManholeDims {
        pipe_od_mm: od,
        flange_od_mm: fd,
        flange_thk_mm: ft,
        cover_thk_mm: ct,
        bolt_circle_mm: bc,
        bolt_hole_mm: bh,
        bolt_count: bn,
    }
}

/// NB/T 11025-2022 开孔补强圈标准外径 D2（mm），按接管 DN 查表。
pub fn repad_standard_od(dn: f64) -> Option<f64> {
    // (dn, D2_mm) — NB/T 11025-2022 表 1 常用档位
    const TABLE: &[(f64, f64)] = &[
        (50.0, 125.0),
        (65.0, 150.0),
        (80.0, 170.0),
        (100.0, 200.0),
        (125.0, 235.0),
        (150.0, 270.0),
        (200.0, 345.0),
        (250.0, 425.0),
        (300.0, 495.0),
        (350.0, 550.0),
        (400.0, 625.0),
        (450.0, 700.0),
        (500.0, 775.0),
        (600.0, 920.0),
        (700.0, 1060.0),
        (800.0, 1200.0),
    ];
    TABLE
        .iter()
        .find(|(d, _)| (*d - dn).abs() < 1e-6)
        .map(|(_, d2)| *d2)
}

/// NB/T 47065.1-2018 卧式鞍座标准典型尺寸（按容器内径 Di 与型式 A/BI/BII 查表）。
#[derive(Debug, Clone, Copy)]
pub struct SaddleStandardDims {
    pub saddle_width_mm: f64,
    pub base_width_mm: f64,
    pub base_thk_mm: f64,
    pub web_thk_mm: f64,
    pub wear_thk_mm: f64,
    pub center_height_mm: f64,
}

pub fn saddle_standard_dims(di_mm: f64, saddle_type: &str) -> SaddleStandardDims {
    let is_heavy = !saddle_type.eq_ignore_ascii_case("A");
    // 典型档位：DN1000 / 1600 / 2000 / 2400 / 3000 / 3200+
    if di_mm <= 1100.0 {
        SaddleStandardDims { saddle_width_mm: 200.0, base_width_mm: 860.0, base_thk_mm: 16.0, web_thk_mm: 10.0, wear_thk_mm: 10.0, center_height_mm: di_mm / 2.0 + 300.0 }
    } else if di_mm <= 1700.0 {
        SaddleStandardDims { saddle_width_mm: 240.0, base_width_mm: 1320.0, base_thk_mm: 18.0, web_thk_mm: 10.0, wear_thk_mm: 12.0, center_height_mm: di_mm / 2.0 + 350.0 }
    } else if di_mm <= 2200.0 {
        SaddleStandardDims { saddle_width_mm: 280.0, base_width_mm: 1700.0, base_thk_mm: 20.0, web_thk_mm: 12.0, wear_thk_mm: 12.0, center_height_mm: di_mm / 2.0 + 400.0 }
    } else if di_mm <= 2600.0 {
        SaddleStandardDims { saddle_width_mm: 300.0, base_width_mm: 2040.0, base_thk_mm: 22.0, web_thk_mm: if is_heavy { 14.0 } else { 12.0 }, wear_thk_mm: 14.0, center_height_mm: di_mm / 2.0 + 450.0 }
    } else if di_mm <= 3100.0 {
        SaddleStandardDims { saddle_width_mm: 350.0, base_width_mm: 2560.0, base_thk_mm: 26.0, web_thk_mm: if is_heavy { 16.0 } else { 14.0 }, wear_thk_mm: 16.0, center_height_mm: di_mm / 2.0 + 500.0 }
    } else {
        SaddleStandardDims { saddle_width_mm: 400.0, base_width_mm: (di_mm * 0.85).round(), base_thk_mm: 30.0, web_thk_mm: 18.0, wear_thk_mm: 18.0, center_height_mm: di_mm / 2.0 + 550.0 }
    }
}

/// NB/T 47065.3-2018 耳式支座典型尺寸表（B1~B8 / C1~C7）。
#[derive(Debug, Clone, Copy)]
pub struct EarLugDims {
    pub base_width_mm: f64,
    pub base_depth_mm: f64,
    pub base_thk_mm: f64,
    pub height_mm: f64,
    pub web_thk_mm: f64,
    pub pad_thk_mm: f64,
    pub bolt_hole_mm: f64,
}

pub fn ear_lug_dims(model: &str) -> EarLugDims {
    let m = model.trim().to_ascii_uppercase();
    let level: u32 = m
        .chars()
        .skip(1)
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .unwrap_or(5);
    let is_c = m.starts_with('C');
    let base = match level {
        1 => EarLugDims { base_width_mm: 110.0, base_depth_mm: 100.0, base_thk_mm: 10.0, height_mm: 160.0, web_thk_mm: 8.0, pad_thk_mm: 8.0, bolt_hole_mm: 22.0 },
        2 => EarLugDims { base_width_mm: 140.0, base_depth_mm: 115.0, base_thk_mm: 12.0, height_mm: 200.0, web_thk_mm: 10.0, pad_thk_mm: 10.0, bolt_hole_mm: 26.0 },
        3 => EarLugDims { base_width_mm: 170.0, base_depth_mm: 135.0, base_thk_mm: 14.0, height_mm: 240.0, web_thk_mm: 10.0, pad_thk_mm: 10.0, bolt_hole_mm: 26.0 },
        4 => EarLugDims { base_width_mm: 200.0, base_depth_mm: 155.0, base_thk_mm: 16.0, height_mm: 280.0, web_thk_mm: 12.0, pad_thk_mm: 12.0, bolt_hole_mm: 30.0 },
        5 => EarLugDims { base_width_mm: 230.0, base_depth_mm: 175.0, base_thk_mm: 18.0, height_mm: 320.0, web_thk_mm: 14.0, pad_thk_mm: 12.0, bolt_hole_mm: 33.0 },
        6 => EarLugDims { base_width_mm: 270.0, base_depth_mm: 200.0, base_thk_mm: 20.0, height_mm: 360.0, web_thk_mm: 16.0, pad_thk_mm: 14.0, bolt_hole_mm: 39.0 },
        7 => EarLugDims { base_width_mm: 310.0, base_depth_mm: 230.0, base_thk_mm: 24.0, height_mm: 420.0, web_thk_mm: 18.0, pad_thk_mm: 16.0, bolt_hole_mm: 45.0 },
        _ => EarLugDims { base_width_mm: 360.0, base_depth_mm: 260.0, base_thk_mm: 28.0, height_mm: 480.0, web_thk_mm: 20.0, pad_thk_mm: 18.0, bolt_hole_mm: 52.0 },
    };
    if is_c {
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
    pub pad_width_mm: f64,
    pub pad_thk_mm: f64,
}

pub fn lifting_lug_dims(load_ton: f64) -> LiftingLugDims {
    if load_ton <= 2.0 {
        LiftingLugDims { width_mm: 140.0, height_mm: 140.0, thickness_mm: 16.0, hole_dia_mm: 32.0, pad_width_mm: 220.0, pad_thk_mm: 10.0 }
    } else if load_ton <= 5.0 {
        LiftingLugDims { width_mm: 180.0, height_mm: 180.0, thickness_mm: 20.0, hole_dia_mm: 42.0, pad_width_mm: 280.0, pad_thk_mm: 12.0 }
    } else if load_ton <= 10.0 {
        LiftingLugDims { width_mm: 240.0, height_mm: 220.0, thickness_mm: 28.0, hole_dia_mm: 56.0, pad_width_mm: 360.0, pad_thk_mm: 14.0 }
    } else if load_ton <= 20.0 {
        LiftingLugDims { width_mm: 300.0, height_mm: 280.0, thickness_mm: 36.0, hole_dia_mm: 72.0, pad_width_mm: 440.0, pad_thk_mm: 16.0 }
    } else {
        LiftingLugDims { width_mm: 380.0, height_mm: 340.0, thickness_mm: 48.0, hole_dia_mm: 90.0, pad_width_mm: 540.0, pad_thk_mm: 20.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 黄金锚点：HG/T 20592-2009 原件（本机 p44~p46，表 8.2.3-3/4/5）
    /// Vision OCR 逐行重建后抽查锚定，防止后续改动漂移。
    #[test]
    fn pn25_rows_match_original() {
        let d = flange_dims("HG/T 20592-2009", "PN25", 100.0, 114.3);
        assert_eq!(d.od_mm, 235.0);
        assert_eq!(d.thickness_mm, 24.0);
        assert_eq!(d.bolt_circle_mm, 190.0);
        assert_eq!(d.bolt_hole_mm, 22.0);
        assert_eq!(d.bolt_count, 8);
        let d2 = flange_dims("HG/T 20592-2009", "PN25", 300.0, 323.9);
        assert_eq!(d2.od_mm, 485.0);
        assert_eq!(d2.thickness_mm, 34.0);
        assert_eq!(d2.bolt_circle_mm, 430.0);
        assert_eq!(d2.bolt_count, 16);
    }

    #[test]
    fn pn63_rows_match_original() {
        let d = flange_dims("HG/T 20592-2009", "PN63", 100.0, 114.3);
        assert_eq!(d.od_mm, 250.0);
        assert_eq!(d.thickness_mm, 30.0);
        assert_eq!(d.bolt_circle_mm, 200.0);
        assert_eq!(d.bolt_hole_mm, 26.0);
        assert_eq!(d.bolt_count, 8);
        let d2 = flange_dims("HG/T 20592-2009", "PN63", 150.0, 168.3);
        assert_eq!(d2.od_mm, 345.0);
        assert_eq!(d2.thickness_mm, 36.0);
        assert_eq!(d2.bolt_circle_mm, 280.0);
        assert_eq!(d2.bolt_count, 8);
    }

    #[test]
    fn pn40_rows_unchanged() {
        let d = flange_dims("HG/T 20592-2009", "PN40", 100.0, 114.3);
        assert_eq!(d.od_mm, 235.0);
        assert_eq!(d.thickness_mm, 24.0);
        assert_eq!(d.bolt_circle_mm, 190.0);
        assert_eq!(d.bolt_count, 8);
    }

    #[test]
    fn pn16_rows_unchanged() {
        let d = flange_dims("HG/T 20592-2009", "PN16", 100.0, 114.3);
        assert_eq!(d.od_mm, 220.0);
        assert_eq!(d.thickness_mm, 20.0);
        assert_eq!(d.bolt_circle_mm, 180.0);
        assert_eq!(d.bolt_hole_mm, 18.0);
    }
}

/// 密封面尺寸（HG/T 20592-2009 表 3.2.5-1，本机原件 p14 Vision OCR 重建）。
/// 返回 (密封面直径 d_mm, 凹凸面深度 f2, 榫槽面深度 f3)。
/// - 突面 RF：f1 = 2.0（不随 DN 变）
/// - 凹凸面 FM/M：f2；榫槽面 T/TG：f3
/// d 列随 PN 分档（PN2.5/6/10/16/25/≥40）；榫/槽的 d 采用同 PN 的 d 列（简化表示），
/// 表 3.2.5-1 中 W/X/Y/Z 列的语义未定案前不采用，留 TODO 待图 3.2.5-1 核对。
pub fn facing_dims(rating: &str, dn: f64) -> Option<(f64, f64, f64)> {
    let rat_u = rating.to_ascii_uppercase().replace(' ', "");
    // 列顺序：PN2.5, PN6, PN10, PN16, PN25, ≥40
    const D: &[(f64, [f64; 6])] = &[
        (10.0, [35.0, 35.0, 40.0, 40.0, 40.0, 40.0]),
        (15.0, [40.0, 40.0, 45.0, 45.0, 45.0, 45.0]),
        (20.0, [50.0, 50.0, 58.0, 58.0, 58.0, 58.0]),
        (25.0, [60.0, 60.0, 68.0, 68.0, 68.0, 68.0]),
        (32.0, [70.0, 70.0, 78.0, 78.0, 78.0, 78.0]),
        (40.0, [80.0, 80.0, 88.0, 88.0, 88.0, 88.0]),
        (50.0, [90.0, 90.0, 102.0, 102.0, 102.0, 102.0]),
        (65.0, [110.0, 110.0, 122.0, 122.0, 122.0, 122.0]),
        (80.0, [128.0, 128.0, 138.0, 138.0, 138.0, 138.0]),
        (100.0, [148.0, 148.0, 158.0, 158.0, 162.0, 162.0]),
        (125.0, [178.0, 178.0, 188.0, 188.0, 188.0, 188.0]),
        (150.0, [202.0, 202.0, 212.0, 212.0, 218.0, 218.0]),
        (200.0, [258.0, 258.0, 268.0, 268.0, 278.0, 285.0]),
        (250.0, [312.0, 312.0, 320.0, 320.0, 335.0, 345.0]),
        (300.0, [365.0, 365.0, 370.0, 378.0, 395.0, 410.0]),
        (350.0, [415.0, 415.0, 430.0, 428.0, 450.0, 465.0]),
        (400.0, [465.0, 465.0, 482.0, 490.0, 505.0, 535.0]),
        (450.0, [520.0, 520.0, 532.0, 550.0, 555.0, 560.0]),
        (500.0, [570.0, 570.0, 585.0, 610.0, 615.0, 615.0]),
        (600.0, [670.0, 670.0, 685.0, 725.0, 720.0, 735.0]),
    ];
    let col = if rat_u.contains("63") || rat_u.contains("100") || rat_u.contains("160") {
        5usize // ≥40（PN40/63/100/160 同列）
    } else if rat_u.contains("40") {
        5usize
    } else if rat_u.contains("25") {
        4usize
    } else if rat_u.contains("16") {
        3usize
    } else if rat_u.contains("10") {
        2usize
    } else if rat_u.contains("2.5") {
        0usize
    } else {
        1usize // PN6
    };
    let row = D.iter().find(|(k, _)| (k - dn).abs() < 1e-6)?;
    let d = row.1[col];
    let (f2, f3) = if dn <= 80.0 {
        (4.5, 4.0)
    } else if dn <= 300.0 {
        (5.0, 4.5)
    } else {
        (5.5, 5.0)
    };
    Some((d, f2, f3))
}

#[cfg(test)]
mod facing_tests {
    use super::*;

    /// 黄金锚点：表 3.2.5-1（原件 p14）。
    #[test]
    fn facing_depths_split_f2_f3() {
        let (d, f2, f3) = facing_dims("PN16", 100.0).expect("PN16 DN100");
        assert_eq!(d, 158.0);
        assert_eq!(f2, 5.0); // 凹凸
        assert_eq!(f3, 4.5); // 榫槽
    }

    #[test]
    fn facing_column_follows_rating() {
        let (d10, _, _) = facing_dims("PN10", 100.0).expect("PN10");
        let (d25, _, _) = facing_dims("PN25", 100.0).expect("PN25");
        let (d40, _, _) = facing_dims("PN40", 100.0).expect("PN40");
        assert_eq!(d10, 158.0);
        assert_eq!(d25, 162.0);
        assert_eq!(d40, 162.0);
        let (d63, _, _) = facing_dims("PN63", 100.0).expect("PN63");
        assert_eq!(d63, 162.0);
    }

    #[test]
    fn facing_depth_steps_by_dn() {
        assert_eq!(facing_dims("PN16", 50.0).unwrap().1, 4.5);
        assert_eq!(facing_dims("PN16", 50.0).unwrap().2, 4.0);
        assert_eq!(facing_dims("PN16", 350.0).unwrap().1, 5.5);
        assert_eq!(facing_dims("PN16", 350.0).unwrap().2, 5.0);
    }

    #[test]
    fn dn350_keeps_original_pn_irregularity() {
        // 原件 DN350: PN10=430 > PN16=428（标准原文如此，非笔误）
        assert_eq!(facing_dims("PN10", 350.0).unwrap().0, 430.0);
        assert_eq!(facing_dims("PN16", 350.0).unwrap().0, 428.0);
    }
}
