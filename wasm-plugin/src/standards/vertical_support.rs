//! 立式容器支座标准（NB/T 47065.2/.3/.4/.5-2018 / NB/T 47041-2014）。

pub use crate::standards::data::parts_ext_data::ring_support_dims;

/// NB/T 47065.3-2018 耳式支座 1:1 完整尺寸表（A1~A8 / B1~B8 / C1~C8，表 2~4）。
#[derive(Debug, Clone, Copy)]
pub struct EarLugDims {
    pub base_width_mm: f64,         // l1（底板切向宽）
    pub base_depth_mm: f64,         // b1（底板径向深）
    pub base_thk_mm: f64,           // δ1
    pub height_mm: f64,             // H
    pub web_thk_mm: f64,            // δ2
    pub web_depth_mm: f64,          // l2（筋板径向总外伸长度）
    pub web_spacing_mm: f64,        // b2（双筋板间距）
    pub pad_width_mm: f64,          // b3
    pub pad_height_mm: f64,         // l3
    pub pad_thk_mm: f64,            // δ3
    pub bolt_radial_offset_mm: f64, // s1
    pub bolt_pitch_mm: f64,         // c（双螺栓孔间距，0 为单孔）
    pub cover_e_mm: f64,            // e（筋板顶部承压台长度）
    pub cover_width_mm: f64,        // b4
    pub cover_thk_mm: f64,          // δ4（0 为无盖板）
    pub bolt_hole_mm: f64,          // d
}

pub fn ear_lug_dims(model: &str) -> EarLugDims {
    let m = model.trim().to_ascii_uppercase();
    let level: usize = m
        .chars()
        .skip(1)
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse::<usize>()
        .unwrap_or(5)
        .clamp(1, 8);
    // (H, l1, δ1, s1, c, b1, b2, δ2, l2, l3, b3, δ3, e, b4, δ4, d) — 严格对齐 NB/T 47065.3-2018 表 2~4
    type EarLugRow = (
        f64,
        f64,
        f64,
        f64,
        f64,
        f64,
        f64,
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
    const TABLE_A: &[EarLugRow] = &[
        (125.0, 100.0, 6.0, 30.0, 0.0, 60.0, 70.0, 4.0, 80.0, 160.0, 125.0, 6.0, 20.0, 30.0, 0.0, 24.0),
        (160.0, 125.0, 8.0, 40.0, 0.0, 80.0, 90.0, 5.0, 100.0, 200.0, 160.0, 6.0, 24.0, 30.0, 0.0, 24.0),
        (200.0, 160.0, 10.0, 50.0, 0.0, 105.0, 110.0, 6.0, 125.0, 250.0, 200.0, 8.0, 30.0, 30.0, 0.0, 30.0),
        (250.0, 200.0, 14.0, 70.0, 0.0, 140.0, 140.0, 8.0, 160.0, 315.0, 250.0, 8.0, 40.0, 30.0, 0.0, 30.0),
        (320.0, 250.0, 16.0, 90.0, 0.0, 180.0, 180.0, 10.0, 200.0, 400.0, 320.0, 10.0, 48.0, 30.0, 0.0, 30.0),
        (400.0, 320.0, 20.0, 115.0, 0.0, 230.0, 230.0, 12.0, 250.0, 500.0, 400.0, 12.0, 60.0, 50.0, 12.0, 36.0),
        (480.0, 375.0, 22.0, 130.0, 0.0, 280.0, 280.0, 14.0, 300.0, 600.0, 480.0, 14.0, 70.0, 50.0, 14.0, 36.0),
        (600.0, 480.0, 26.0, 145.0, 0.0, 360.0, 350.0, 16.0, 380.0, 720.0, 600.0, 16.0, 72.0, 50.0, 16.0, 36.0),
    ];
    const TABLE_B: &[EarLugRow] = &[
        (125.0, 100.0, 6.0, 30.0, 0.0, 60.0, 70.0, 5.0, 160.0, 160.0, 125.0, 6.0, 20.0, 50.0, 0.0, 24.0),
        (160.0, 125.0, 8.0, 40.0, 0.0, 80.0, 90.0, 6.0, 180.0, 200.0, 160.0, 6.0, 24.0, 50.0, 0.0, 24.0),
        (200.0, 160.0, 10.0, 50.0, 0.0, 105.0, 110.0, 8.0, 205.0, 250.0, 200.0, 8.0, 30.0, 50.0, 0.0, 30.0),
        (250.0, 200.0, 14.0, 70.0, 0.0, 140.0, 140.0, 10.0, 290.0, 315.0, 250.0, 8.0, 40.0, 70.0, 0.0, 30.0),
        (320.0, 250.0, 16.0, 90.0, 0.0, 180.0, 180.0, 12.0, 330.0, 400.0, 320.0, 10.0, 48.0, 70.0, 0.0, 30.0),
        (400.0, 320.0, 20.0, 115.0, 0.0, 230.0, 230.0, 14.0, 380.0, 500.0, 400.0, 12.0, 60.0, 100.0, 14.0, 36.0),
        (480.0, 375.0, 22.0, 130.0, 0.0, 280.0, 270.0, 16.0, 430.0, 600.0, 480.0, 14.0, 70.0, 100.0, 16.0, 36.0),
        (600.0, 480.0, 26.0, 145.0, 0.0, 360.0, 350.0, 18.0, 510.0, 720.0, 600.0, 16.0, 72.0, 100.0, 18.0, 36.0),
    ];
    const TABLE_C: &[EarLugRow] = &[
        (200.0, 130.0, 8.0, 40.0, 0.0, 80.0, 80.0, 6.0, 250.0, 260.0, 170.0, 6.0, 30.0, 50.0, 8.0, 24.0),
        (250.0, 160.0, 12.0, 40.0, 0.0, 80.0, 100.0, 6.0, 280.0, 310.0, 210.0, 6.0, 30.0, 50.0, 10.0, 30.0),
        (300.0, 200.0, 14.0, 50.0, 0.0, 105.0, 130.0, 8.0, 300.0, 370.0, 260.0, 8.0, 35.0, 50.0, 12.0, 30.0),
        (360.0, 250.0, 18.0, 70.0, 90.0, 140.0, 170.0, 10.0, 390.0, 430.0, 320.0, 8.0, 35.0, 70.0, 12.0, 30.0),
        (430.0, 300.0, 22.0, 90.0, 120.0, 180.0, 210.0, 12.0, 430.0, 510.0, 380.0, 10.0, 40.0, 70.0, 14.0, 30.0),
        (480.0, 360.0, 24.0, 115.0, 160.0, 230.0, 260.0, 14.0, 480.0, 570.0, 450.0, 12.0, 45.0, 100.0, 14.0, 36.0),
        (540.0, 440.0, 28.0, 130.0, 200.0, 280.0, 310.0, 16.0, 530.0, 630.0, 540.0, 14.0, 45.0, 100.0, 16.0, 36.0),
        (650.0, 540.0, 30.0, 140.0, 280.0, 360.0, 400.0, 18.0, 600.0, 750.0, 650.0, 16.0, 50.0, 100.0, 18.0, 36.0),
    ];
    let row = if m.starts_with('A') {
        TABLE_A[level - 1]
    } else if m.starts_with('C') {
        TABLE_C[level - 1]
    } else {
        TABLE_B[level - 1]
    };
    EarLugDims {
        base_width_mm: row.1,
        base_depth_mm: row.5,
        base_thk_mm: row.2,
        height_mm: row.0,
        web_thk_mm: row.7,
        web_depth_mm: row.8,
        web_spacing_mm: row.6,
        pad_width_mm: row.10,
        pad_height_mm: row.9,
        pad_thk_mm: row.11,
        bolt_radial_offset_mm: row.3,
        bolt_pitch_mm: row.4,
        cover_e_mm: row.12,
        cover_width_mm: row.13,
        cover_thk_mm: row.14,
        bolt_hole_mm: row.15,
    }
}

/// NB/T 47065.2-2018 腿式支座（AN/A 表 2、BN/B 表 3、CN/C 表 4）1:1 精确尺寸表。
#[derive(Debug, Clone, Copy)]
pub struct LegSupportDims {
    pub count: u32,
    pub pipe_od_mm: f64,
    pub pipe_wall_mm: f64,
    pub base_width_mm: f64,     // B
    pub base_thk_mm: f64,       // δb
    /// 盖板边长/外径（A：l；C：l1；B：钢管外径 + 2×40 周边等宽）
    pub cap_width_mm: f64,
    /// 盖板另一方向尺寸（A：l；C：l2；B：同外径）
    pub cap_depth_mm: f64,
    /// 盖板厚度（A：3 mm；C：6 mm；B：6 mm）
    pub cover_thk_mm: f64,
    /// 垫板宽度 Aφ（切向）
    pub wear_w_mm: f64,
    /// 垫板长度 Ax（轴向）
    pub wear_h_mm: f64,
    pub bolt_hole_mm: f64,      // db
    pub bolt_offset_l0_mm: f64, // L0（表 3/4 地脚螺栓孔偏置距）
    pub max_len_mm: f64,        // Homax
    /// CN/C 型 H 型钢腹板厚度 t1（其他型式 0）
    pub web_thk_mm: f64,
    /// CN/C 型 H 型钢翼板厚度 t2（其他型式 0）
    pub flange_thk_mm: f64,
}

/// 按型式（AN/A 角钢表 2、BN/B 钢管表 3、CN/C H型钢表 4）与内径查 NB/T 47065.2-2018 腿式支座 1:1 尺寸。
pub fn leg_support_dims_for(leg_type: &str, di_mm: f64) -> LegSupportDims {
    let lt = leg_type.trim().to_ascii_uppercase();
    // (dn_max, n, Homax, 截面宽/管外径, 厚/翼板 t2, B, δb, cap_w/l1, cap_d/l2, 垫板宽 Aφ, 垫板长 Ax, db, L0)
    type LegRow = (f64, u32, f64, f64, f64, f64, f64, f64, f64, f64, f64, f64, f64);
    const TABLE_AN: &[LegRow] = &[
        (300.0, 3, 600.0, 50.0, 5.0, 90.0, 12.0, 130.0, 130.0, 190.0, 105.0, 20.0, 25.0),
        (500.0, 3, 800.0, 63.0, 8.0, 103.0, 16.0, 160.0, 160.0, 220.0, 140.0, 20.0, 30.0),
        (700.0, 3, 800.0, 80.0, 10.0, 120.0, 20.0, 190.0, 190.0, 260.0, 180.0, 24.0, 35.0),
        (900.0, 4, 1000.0, 90.0, 10.0, 130.0, 20.0, 200.0, 200.0, 280.0, 200.0, 24.0, 40.0),
        (1100.0, 4, 1000.0, 100.0, 12.0, 140.0, 22.0, 220.0, 220.0, 300.0, 220.0, 24.0, 45.0),
        (9999.0, 4, 1100.0, 110.0, 12.0, 150.0, 22.0, 230.0, 230.0, 320.0, 240.0, 24.0, 50.0),
    ];
    const TABLE_BN: &[LegRow] = &[
        (600.0, 3, 1000.0, 76.0, 7.0, 150.0, 22.0, 156.0, 156.0, 140.0, 150.0, 24.0, 50.0),
        (700.0, 3, 1000.0, 76.0, 7.0, 150.0, 22.0, 156.0, 156.0, 140.0, 150.0, 24.0, 50.0),
        (800.0, 3, 1000.0, 89.0, 7.0, 160.0, 26.0, 169.0, 169.0, 150.0, 180.0, 24.0, 55.0),
        (900.0, 3, 1000.0, 89.0, 7.0, 160.0, 26.0, 169.0, 169.0, 150.0, 180.0, 24.0, 55.0),
        (1000.0, 4, 1100.0, 108.0, 7.0, 170.0, 28.0, 188.0, 188.0, 170.0, 200.0, 24.0, 65.0),
        (1100.0, 4, 1100.0, 108.0, 7.0, 170.0, 28.0, 188.0, 188.0, 170.0, 200.0, 24.0, 65.0),
        (1200.0, 4, 1100.0, 114.0, 7.0, 190.0, 28.0, 194.0, 194.0, 180.0, 220.0, 24.0, 70.0),
        (1300.0, 4, 1100.0, 114.0, 7.0, 190.0, 28.0, 194.0, 194.0, 180.0, 220.0, 24.0, 70.0),
        (1400.0, 4, 1200.0, 140.0, 7.0, 200.0, 30.0, 220.0, 220.0, 200.0, 260.0, 26.0, 85.0),
        (1500.0, 4, 1200.0, 140.0, 7.0, 200.0, 30.0, 220.0, 220.0, 200.0, 260.0, 26.0, 85.0),
        (1600.0, 4, 1200.0, 168.0, 7.0, 220.0, 32.0, 248.0, 248.0, 230.0, 300.0, 26.0, 100.0),
    ];
    const TABLE_CN: &[LegRow] = &[
        (1000.0, 4, 1200.0, 150.0, 10.0, 210.0, 22.0, 270.0, 220.0, 260.0, 350.0, 28.0, 55.0),
        (1100.0, 4, 1200.0, 150.0, 12.0, 210.0, 22.0, 270.0, 220.0, 260.0, 350.0, 28.0, 55.0),
        (1200.0, 4, 1200.0, 150.0, 12.0, 210.0, 22.0, 270.0, 220.0, 260.0, 350.0, 28.0, 55.0),
        (1300.0, 4, 1400.0, 180.0, 12.0, 240.0, 24.0, 310.0, 250.0, 290.0, 410.0, 28.0, 60.0),
        (1400.0, 4, 1400.0, 180.0, 14.0, 240.0, 24.0, 310.0, 250.0, 290.0, 410.0, 28.0, 60.0),
        (1500.0, 4, 1400.0, 180.0, 14.0, 240.0, 24.0, 310.0, 250.0, 290.0, 410.0, 28.0, 60.0),
        (1600.0, 4, 1400.0, 180.0, 14.0, 240.0, 24.0, 310.0, 250.0, 290.0, 410.0, 28.0, 60.0),
        (1700.0, 4, 1800.0, 200.0, 14.0, 260.0, 26.0, 340.0, 270.0, 310.0, 450.0, 34.0, 65.0),
        (1800.0, 4, 1800.0, 200.0, 14.0, 260.0, 26.0, 340.0, 270.0, 310.0, 450.0, 34.0, 65.0),
        (1900.0, 4, 2000.0, 250.0, 14.0, 310.0, 26.0, 410.0, 320.0, 360.0, 550.0, 34.0, 80.0),
        (2000.0, 4, 2000.0, 250.0, 14.0, 310.0, 26.0, 410.0, 320.0, 360.0, 550.0, 34.0, 80.0),
    ];
    let is_a = lt.starts_with('A');
    let is_c = lt.starts_with('C');
    let table = if is_a {
        TABLE_AN
    } else if is_c {
        TABLE_CN
    } else {
        TABLE_BN
    };
    let r = table
        .iter()
        .find(|r| di_mm <= r.0)
        .unwrap_or_else(|| table.last().expect("leg table non-empty"));
    let (cover_thk_mm, web_thk_mm, flange_thk_mm) = if is_c {
        (6.0, 8.0, r.4)
    } else if is_a {
        (3.0, 0.0, 0.0)
    } else {
        (6.0, 0.0, 0.0)
    };
    LegSupportDims {
        count: r.1,
        pipe_od_mm: r.3,
        pipe_wall_mm: r.4,
        base_width_mm: r.5,
        base_thk_mm: r.6,
        cap_width_mm: r.7,
        cap_depth_mm: r.8,
        cover_thk_mm,
        wear_w_mm: r.9,
        wear_h_mm: r.10,
        bolt_hole_mm: r.11,
        bolt_offset_l0_mm: r.12,
        max_len_mm: r.2,
        web_thk_mm,
        flange_thk_mm,
    }
}

/// NB/T 47065.4-2018 支承式支座（A1~A6 钢板焊制表 2 / B1~B8 钢管焊制表 3）1:1 尺寸表。
#[derive(Debug, Clone, Copy)]
pub struct BracketSupportDims {
    pub is_pipe: bool,
    pub height_mm: f64,      // h
    pub base_l_mm: f64,      // l1 (A) / b (B)
    pub base_b_mm: f64,      // b1 (A) / b (B)
    pub base_thk_mm: f64,    // δ1
    pub col_od_mm: f64,      // 0 (A) / d2 (B)
    pub web_thk_mm: f64,     // δ2
    pub web_spacing_mm: f64, // b2 (A 型双筋中心距)
    pub pad_w_mm: f64,       // b3 (A) / d3 (B)
    pub pad_h_mm: f64,       // l2 (A) / d3 (B)
    pub pad_thk_mm: f64,     // δ3
    pub bolt_offset_mm: f64, // s1 (A) / d4/2 (B)
    pub bolt_hole_mm: f64,   // d (A) / d5 (B)
}

pub fn bracket_support_dims(model: &str, di_mm: f64) -> BracketSupportDims {
    let m = model.trim().to_ascii_uppercase();
    let is_pipe = m.starts_with('B');
    let explicit_no: Option<usize> = m
        .chars()
        .skip(1)
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse::<usize>()
        .ok();
    if is_pipe {
        // NB/T 47065.4-2018 表 3 B1~B8: (DN_max, h, b, δ1, d2, δ2, d3, δ3, d4, d5)
        type BracketBRow = (f64, f64, f64, f64, f64, f64, f64, f64, f64, f64);
        const TABLE_B: &[BracketBRow] = &[
            (
                900.0, 310.0, 150.0, 10.0, 89.0, 4.0, 120.0, 6.0, 160.0, 20.0,
            ),
            (
                1200.0, 330.0, 160.0, 12.0, 108.0, 4.0, 150.0, 8.0, 180.0, 20.0,
            ),
            (
                1600.0, 350.0, 210.0, 16.0, 159.0, 4.5, 220.0, 8.0, 235.0, 24.0,
            ),
            (
                2200.0, 400.0, 250.0, 20.0, 219.0, 6.0, 290.0, 10.0, 295.0, 24.0,
            ),
            (
                2600.0, 420.0, 300.0, 22.0, 273.0, 8.0, 360.0, 12.0, 350.0, 24.0,
            ),
            (
                3200.0, 460.0, 350.0, 24.0, 325.0, 8.0, 420.0, 14.0, 405.0, 24.0,
            ),
            (
                3600.0, 490.0, 410.0, 26.0, 377.0, 9.0, 490.0, 16.0, 470.0, 24.0,
            ),
            (
                9999.0, 510.0, 460.0, 28.0, 426.0, 9.0, 550.0, 18.0, 530.0, 30.0,
            ),
        ];
        let r = if let Some(no) = explicit_no {
            TABLE_B[no.clamp(1, 8) - 1]
        } else {
            *TABLE_B
                .iter()
                .find(|r| di_mm <= r.0)
                .unwrap_or_else(|| TABLE_B.last().expect("bracket B table non-empty"))
        };
        BracketSupportDims {
            is_pipe: true,
            height_mm: r.1,
            base_l_mm: r.2,
            base_b_mm: r.2,
            base_thk_mm: r.3,
            col_od_mm: r.4,
            web_thk_mm: r.5,
            web_spacing_mm: 0.0,
            pad_w_mm: r.6,
            pad_h_mm: r.6,
            pad_thk_mm: r.7,
            bolt_offset_mm: r.8 * 0.5,
            bolt_hole_mm: r.9,
        }
    } else {
        // NB/T 47065.4-2018 表 2 A1~A6: (DN_max, h, l1, b1, δ1, s1, l2, b2, δ2, b3, δ3, d)
        type BracketARow = (f64, f64, f64, f64, f64, f64, f64, f64, f64, f64, f64, f64);
        const TABLE_A: &[BracketARow] = &[
            (
                1000.0, 350.0, 130.0, 90.0, 8.0, 45.0, 150.0, 110.0, 8.0, 190.0, 8.0, 24.0,
            ),
            (
                1400.0, 420.0, 170.0, 120.0, 10.0, 60.0, 180.0, 140.0, 10.0, 240.0, 10.0, 24.0,
            ),
            (
                1800.0, 460.0, 210.0, 160.0, 14.0, 80.0, 240.0, 180.0, 12.0, 300.0, 12.0, 30.0,
            ),
            (
                2200.0, 500.0, 230.0, 180.0, 16.0, 90.0, 270.0, 200.0, 14.0, 320.0, 14.0, 30.0,
            ),
            (
                2600.0, 540.0, 260.0, 210.0, 20.0, 95.0, 330.0, 230.0, 14.0, 370.0, 16.0, 36.0,
            ),
            (
                9999.0, 580.0, 290.0, 240.0, 24.0, 110.0, 360.0, 250.0, 16.0, 390.0, 18.0, 36.0,
            ),
        ];
        let r = if let Some(no) = explicit_no {
            TABLE_A[no.clamp(1, 6) - 1]
        } else {
            *TABLE_A
                .iter()
                .find(|r| di_mm <= r.0)
                .unwrap_or_else(|| TABLE_A.last().expect("bracket A table non-empty"))
        };
        BracketSupportDims {
            is_pipe: false,
            height_mm: r.1,
            base_l_mm: r.2,
            base_b_mm: r.3,
            base_thk_mm: r.4,
            col_od_mm: 0.0,
            web_thk_mm: r.8,
            web_spacing_mm: r.7,
            pad_w_mm: r.9,
            pad_h_mm: r.6,
            pad_thk_mm: r.10,
            bolt_offset_mm: r.5,
            bolt_hole_mm: r.11,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ear_lug_and_bracket_geometry_invariants_across_all_models() {
        for series in ['A', 'B', 'C'] {
            for lvl in 1..=8 {
                let model = format!("{series}{lvl}");
                let dims = ear_lug_dims(&model);
                assert!(
                    dims.web_depth_mm >= dims.base_depth_mm,
                    "{model}: 总外伸 l2 ({}) 须不小于底板深 b1 ({})",
                    dims.web_depth_mm,
                    dims.base_depth_mm
                );
                assert!(
                    dims.web_spacing_mm > dims.bolt_hole_mm,
                    "{model}: 双筋中心距 b2 ({}) 须大于螺栓孔径 d ({})",
                    dims.web_spacing_mm,
                    dims.bolt_hole_mm
                );
                assert!(dims.pad_width_mm > 0.0 && dims.pad_height_mm > 0.0);
            }
        }
        for i in 1..=6 {
            let a = bracket_support_dims(&format!("A{i}"), 1000.0);
            assert!(!a.is_pipe && a.web_spacing_mm > a.bolt_hole_mm);
        }
        for i in 1..=8 {
            let b = bracket_support_dims(&format!("B{i}"), 1000.0);
            assert!(b.is_pipe && b.pad_w_mm > b.col_od_mm);
        }
    }
}

