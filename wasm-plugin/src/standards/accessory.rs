//! 吊耳、视镜与安全附件标准（HG/T 21574-2018 / NB/T 47017-2011 / GB 4053.1/.3-2025，2027-01-01 实施）。

pub use crate::standards::data::fittings_safety_data::{
    elbow_bend_radius_mm, find_breather_arrestor, find_elbow, find_rupture_disc, find_safety_valve,
};
pub use crate::standards::data::parts_ext_data::ax_trunnion_lug_dims;
pub use crate::standards::data::pipe_fittings_ext_data::{
    find_pipe_cap, find_pipe_flange_gasket, find_reducer, find_spectacle_blind, find_tee,
};
pub use crate::standards::data::structural_steel_data::{
    find_structural_steel, StructuralSteelSpec,
};

/// HG/T 21574-2018 吊耳（SP 表 9.0.2 / HP 表 8.0.2 / TPB 表 7.0.2）1:1 尺寸表。
#[derive(Debug, Clone, Copy)]
pub struct LiftingLugDims {
    pub width_mm: f64,
    pub bottom_width_mm: f64,
    #[allow(dead_code)]
    pub height_mm: f64,
    pub hole_center_mm: f64,
    pub thickness_mm: f64,
    pub hole_dia_mm: f64,
    pub pad_width_mm: f64,
    pub pad_height_mm: f64,
    #[allow(dead_code)]
    pub pad_dia_mm: f64,
    pub pad_thk_mm: f64,
    /// SP 双面系绳环板外径 ØD1（HP/TPB 为 0）
    pub ring_od_mm: f64,
    /// SP 双面系绳环板单片厚 S2（HP/TPB 为 0）
    pub ring_thk_mm: f64,
    /// SP 底部倒 U 形焊缝槽宽 F（HP/TPB 为 0）
    pub slot_width_mm: f64,
    /// SP 底部倒 U 形焊缝槽深 L1（HP/TPB 为 0）
    pub slot_height_mm: f64,
    /// SP 吊耳板底边距垫板底边距离 G（HP/TPB 为 0）
    pub pad_bottom_margin_mm: f64,
    /// HP / TPB 两侧斜边外扩倾角 β（标准为 20°；SP 等宽为 0°）
    pub taper_angle_deg: f64,
}

pub fn lifting_lug_dims_for(style: &str, load_ton: f64) -> LiftingLugDims {
    lifting_lug_dims_for_series(style, load_ton, None)
}

/// 按吊耳系列号（TPA/TPB-1~7、HP-1~6）显式选择；`series_no = None` 时按公称吊重升档选择。
/// 表 7.0.2/8.0.2 中 15t 档各有两行（TPB-6/7、HP-5/6），需要 TPB-7/HP-6 时传 `Some(7)`/`Some(6)`。
pub fn lifting_lug_dims_for_series(
    style: &str,
    load_ton: f64,
    series_no: Option<u32>,
) -> LiftingLugDims {
    let s_u = style.trim().to_ascii_uppercase();
    if s_u == "TPB" || s_u == "TPA" {
        // HG/T 21574-2018 表 7.0.2 TPA/TPB-1~7 (load_t, S, D, L, R, L_TP, H_TP)，两侧斜边外扩倾角 β=20°
        const TPB: &[(f64, f64, f64, f64, f64, f64, f64)] = &[
            (1.0, 16.0, 50.0, 80.0, 50.0, 120.0, 60.0),
            (3.5, 18.0, 50.0, 140.0, 65.0, 220.0, 140.0),
            (7.5, 24.0, 80.0, 140.0, 95.0, 310.0, 200.0),
            (10.0, 32.0, 100.0, 140.0, 105.0, 400.0, 200.0),
            (12.5, 34.0, 100.0, 140.0, 105.0, 440.0, 220.0),
            (15.0, 42.0, 105.0, 150.0, 115.0, 500.0, 250.0),
            (15.0, 44.0, 105.0, 150.0, 115.0, 560.0, 280.0),
        ];
        let r = series_no
            .and_then(|n| TPB.get(n.saturating_sub(1) as usize).copied())
            .or_else(|| TPB.iter().find(|r| load_ton <= r.0 + 1e-6).copied())
            .unwrap_or(*TPB.last().unwrap());
        let beta = 20.0_f64.to_radians();
        let dy = r.3 + r.4 * beta.sin();
        let bottom_w = 2.0 * (r.4 * beta.cos() + dy * beta.tan());
        return LiftingLugDims {
            width_mm: r.4 * 2.0,
            bottom_width_mm: bottom_w,
            height_mm: r.3 + r.4,
            hole_center_mm: r.3,
            thickness_mm: r.1,
            hole_dia_mm: r.2,
            pad_width_mm: r.5,
            pad_height_mm: r.6,
            pad_dia_mm: r.4 * 2.0,
            pad_thk_mm: 12.0,
            ring_od_mm: 0.0,
            ring_thk_mm: 0.0,
            slot_width_mm: 0.0,
            slot_height_mm: 0.0,
            pad_bottom_margin_mm: 0.0,
            taper_angle_deg: 20.0,
        };
    } else if s_u == "HP" {
        // HG/T 21574-2018 表 8.0.2 HP-1~HP-6 (load_t, S, D, L, R, L_HP, H_HP)，两侧斜边外扩倾角 β=20°
        // 注：表 8.0.2 中 HP-5 (S=36, 500×250) 与 HP-6 (S=38, 560×280) 同为 15t 档，常规优先命中 HP-5
        const HP: &[(f64, f64, f64, f64, f64, f64, f64)] = &[
            (3.5, 18.0, 50.0, 140.0, 65.0, 220.0, 140.0),
            (7.5, 24.0, 80.0, 140.0, 95.0, 310.0, 200.0),
            (10.0, 32.0, 100.0, 140.0, 105.0, 400.0, 200.0),
            (12.5, 34.0, 100.0, 140.0, 105.0, 440.0, 220.0),
            (15.0, 36.0, 100.0, 140.0, 105.0, 500.0, 250.0),
            (15.0, 38.0, 100.0, 140.0, 105.0, 560.0, 280.0),
        ];
        let r = series_no
            .and_then(|n| HP.get(n.saturating_sub(1) as usize).copied())
            .or_else(|| HP.iter().find(|r| load_ton <= r.0 + 1e-6).copied())
            .unwrap_or(*HP.last().unwrap());
        let beta = 20.0_f64.to_radians();
        let dy = r.3 + r.4 * beta.sin();
        let bottom_w = 2.0 * (r.4 * beta.cos() + dy * beta.tan());
        return LiftingLugDims {
            width_mm: r.4 * 2.0,
            bottom_width_mm: bottom_w,
            height_mm: r.3 + r.4,
            hole_center_mm: r.3,
            thickness_mm: r.1,
            hole_dia_mm: r.2,
            pad_width_mm: r.5,
            pad_height_mm: r.6,
            pad_dia_mm: r.4 * 2.0,
            pad_thk_mm: 12.0,
            ring_od_mm: 0.0,
            ring_thk_mm: 0.0,
            slot_width_mm: 0.0,
            slot_height_mm: 0.0,
            pad_bottom_margin_mm: 0.0,
            taper_angle_deg: 20.0,
        };
    }
    // HG/T 21574-2018 表 9.0.2 SP-1~SP-13 (load_t, S, D, D1, H, H_SP, L1, L_SP, S1)
    // 严格对照图 9.0.1：H=耳板等宽宽度，D1=双面系绳环板外径，L1=底部倒U焊缝槽高，
    // H_SP=弧形垫板周向宽，L_SP=弧形垫板轴向长，S1=垫板厚，S2=系绳环板单片厚，F=倒U槽宽，G=底边距
    type SpRow = (f64, f64, f64, f64, f64, f64, f64, f64, f64);
    const SP: &[SpRow] = &[
        (3.0, 8.0, 50.0, 100.0, 115.0, 130.0, 60.0, 110.0, 8.0),
        (5.0, 10.0, 50.0, 100.0, 120.0, 150.0, 60.0, 110.0, 8.0),
        (8.0, 10.0, 50.0, 100.0, 150.0, 180.0, 80.0, 135.0, 8.0),
        (10.0, 12.0, 80.0, 160.0, 200.0, 250.0, 140.0, 225.0, 10.0),
        (15.0, 16.0, 80.0, 160.0, 220.0, 270.0, 140.0, 230.0, 12.0),
        (20.0, 20.0, 80.0, 160.0, 230.0, 290.0, 140.0, 240.0, 16.0),
        (25.0, 24.0, 90.0, 180.0, 240.0, 310.0, 140.0, 250.0, 20.0),
        (35.0, 30.0, 100.0, 200.0, 260.0, 340.0, 160.0, 285.0, 24.0),
        (50.0, 40.0, 110.0, 220.0, 280.0, 380.0, 160.0, 310.0, 30.0),
        (75.0, 60.0, 120.0, 240.0, 320.0, 440.0, 160.0, 330.0, 40.0),
        (100.0, 70.0, 140.0, 280.0, 350.0, 480.0, 180.0, 365.0, 40.0),
        (150.0, 95.0, 160.0, 320.0, 400.0, 530.0, 220.0, 410.0, 40.0),
        (200.0, 120.0, 180.0, 360.0, 450.0, 600.0, 250.0, 480.0, 40.0),
    ];
    let r = SP
        .iter()
        .find(|r| load_ton <= r.0 + 1e-6)
        .unwrap_or(SP.last().unwrap());
    let g: f64 = if r.0 <= 8.0 { 15.0 } else { 20.0 };
    let g = g.min((r.7 - r.6 - 15.0).max(10.0));
    let l_ext = (r.4 * 1.15).max(160.0);
    let hole_center = (r.7 - g) + l_ext;
    let slot_w = ((r.4 * 0.35 / 5.0).round() * 5.0).clamp(30.0, (r.4 - 44.0).max(30.0));
    let s2 = ((r.1 * 0.75 / 2.0).round() * 2.0).clamp(6.0, r.8);
    LiftingLugDims {
        width_mm: r.4,
        bottom_width_mm: r.4,
        height_mm: hole_center + r.4 * 0.5,
        hole_center_mm: hole_center,
        thickness_mm: r.1,
        hole_dia_mm: r.2,
        pad_width_mm: r.7,
        pad_height_mm: r.5,
        pad_dia_mm: r.3,
        pad_thk_mm: r.8,
        ring_od_mm: r.3,
        ring_thk_mm: s2,
        slot_width_mm: slot_w,
        slot_height_mm: r.6,
        pad_bottom_margin_mm: g,
        taper_angle_deg: 0.0,
    }
}

/// NB/T 47017-2011 表 4 压力容器视镜（DN50/80/100/125/150/200）1:1 尺寸表。
#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub struct SightGlassDims {
    pub od_mm: f64,
    pub bolt_circle_mm: f64,
    pub pipe_od_mm: f64,
    pub neck_height_mm: f64,
    pub total_height_mm: f64,
    pub bolt_count: u32,
}

/// 按 NB/T 47017-2011 表 4 严格查表（未涵盖的 DN 返回 `None`，不静默回退）。
#[allow(dead_code)]
pub fn sight_glass_dims_checked(dn: f64) -> Option<SightGlassDims> {
    // (dn, D, K, G_neck_od, X_total, n_bolts, h1+h2_cover)
    // 注：DN200 按 NB/T 47017-2011 表 4 PN0.6 取 h1=20, h2=36 → 56 mm（PN1.0 为 h1=35, h2=36 → 71 mm）
    const TABLE: &[(f64, f64, f64, f64, f64, u32, f64)] = &[
        (50.0, 115.0, 85.0, 80.0, 175.0, 4, 41.0),
        (80.0, 165.0, 125.0, 110.0, 203.0, 4, 46.0),
        (100.0, 200.0, 160.0, 135.0, 259.0, 8, 50.0),
        (125.0, 220.0, 180.0, 160.0, 312.0, 8, 52.0),
        (150.0, 250.0, 210.0, 185.0, 312.0, 8, 55.0),
        (200.0, 315.0, 270.0, 240.0, 363.0, 8, 56.0),
    ];
    TABLE
        .iter()
        .find(|r| (r.0 - dn).abs() < 1e-6)
        .map(|r| SightGlassDims {
            od_mm: r.1,
            bolt_circle_mm: r.2,
            pipe_od_mm: r.3,
            neck_height_mm: (r.4 - r.6).max(60.0),
            total_height_mm: r.4,
            bolt_count: r.5,
        })
}

/// 按 NB/T 47017-2011 表 4 查表；未收录规格返回 `None`（禁止静默回退到其他 DN 尺寸）。
#[allow(dead_code)]
pub fn sight_glass_dims(dn: f64) -> Option<SightGlassDims> {
    sight_glass_dims_checked(dn)
}

/// 压力容器视镜完整标准记录（NB/T 47017-2011）。
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct SightGlassSpec {
    pub standard: &'static str,
    pub dn_mm: f64,
    pub rating: &'static str,
    /// 法兰外径 D（mm）
    pub od_mm: f64,
    /// 螺栓中心圆 K（mm）
    pub bolt_circle_mm: f64,
    /// 接管/短节外径 G（mm）
    pub pipe_od_mm: f64,
    /// 视镜总高 X（mm）
    pub total_height_mm: f64,
    /// 视镜玻璃直径 d_g（mm）
    pub glass_dia_mm: f64,
    /// 视镜玻璃厚度 δ_g（mm）
    pub glass_thk_mm: f64,
    /// 螺栓规格（如 "M12" / "M16" / "M20"）
    pub bolt_spec: &'static str,
    /// 螺栓孔径 L（mm）
    pub bolt_hole_mm: f64,
    /// 螺栓数量 n
    pub bolt_count: u32,
    /// 参考单套理论质量（kg）
    pub unit_weight_kg: f64,
}

/// NB/T 47017-2011（PN0.6/1.0/1.6/2.5，DN50~DN200）压力容器视镜全表。
/// 注：已移除不存在年号的 HG/T 21619-2020 误录行（化工视镜现行标准为 HG/T 21619-1986，待正版原图核校后再补）。
pub const SIGHT_GLASS_SPECS: &[SightGlassSpec] = &[
    // ── NB/T 47017-2011 压力容器视镜（PN0.6）──
    SightGlassSpec { standard: "NB/T 47017-2011", dn_mm: 50.0, rating: "PN0.6", od_mm: 115.0, bolt_circle_mm: 85.0, pipe_od_mm: 80.0, total_height_mm: 175.0, glass_dia_mm: 65.0, glass_thk_mm: 12.0, bolt_spec: "M12", bolt_hole_mm: 14.0, bolt_count: 4, unit_weight_kg: 3.1 },
    SightGlassSpec { standard: "NB/T 47017-2011", dn_mm: 80.0, rating: "PN0.6", od_mm: 165.0, bolt_circle_mm: 125.0, pipe_od_mm: 110.0, total_height_mm: 203.0, glass_dia_mm: 100.0, glass_thk_mm: 15.0, bolt_spec: "M16", bolt_hole_mm: 18.0, bolt_count: 4, unit_weight_kg: 6.2 },
    SightGlassSpec { standard: "NB/T 47017-2011", dn_mm: 100.0, rating: "PN0.6", od_mm: 200.0, bolt_circle_mm: 160.0, pipe_od_mm: 135.0, total_height_mm: 259.0, glass_dia_mm: 125.0, glass_thk_mm: 18.0, bolt_spec: "M16", bolt_hole_mm: 18.0, bolt_count: 8, unit_weight_kg: 10.4 },
    SightGlassSpec { standard: "NB/T 47017-2011", dn_mm: 125.0, rating: "PN0.6", od_mm: 220.0, bolt_circle_mm: 180.0, pipe_od_mm: 160.0, total_height_mm: 312.0, glass_dia_mm: 150.0, glass_thk_mm: 20.0, bolt_spec: "M16", bolt_hole_mm: 18.0, bolt_count: 8, unit_weight_kg: 14.2 },
    SightGlassSpec { standard: "NB/T 47017-2011", dn_mm: 150.0, rating: "PN0.6", od_mm: 250.0, bolt_circle_mm: 210.0, pipe_od_mm: 185.0, total_height_mm: 312.0, glass_dia_mm: 175.0, glass_thk_mm: 22.0, bolt_spec: "M16", bolt_hole_mm: 18.0, bolt_count: 8, unit_weight_kg: 18.6 },
    SightGlassSpec { standard: "NB/T 47017-2011", dn_mm: 200.0, rating: "PN0.6", od_mm: 315.0, bolt_circle_mm: 270.0, pipe_od_mm: 240.0, total_height_mm: 363.0, glass_dia_mm: 225.0, glass_thk_mm: 25.0, bolt_spec: "M20", bolt_hole_mm: 22.0, bolt_count: 8, unit_weight_kg: 31.5 },
    // ── NB/T 47017-2011 压力容器视镜（PN1.0）──
    SightGlassSpec { standard: "NB/T 47017-2011", dn_mm: 50.0, rating: "PN1.0", od_mm: 115.0, bolt_circle_mm: 85.0, pipe_od_mm: 80.0, total_height_mm: 175.0, glass_dia_mm: 65.0, glass_thk_mm: 12.0, bolt_spec: "M12", bolt_hole_mm: 14.0, bolt_count: 4, unit_weight_kg: 3.3 },
    SightGlassSpec { standard: "NB/T 47017-2011", dn_mm: 80.0, rating: "PN1.0", od_mm: 165.0, bolt_circle_mm: 125.0, pipe_od_mm: 110.0, total_height_mm: 203.0, glass_dia_mm: 100.0, glass_thk_mm: 15.0, bolt_spec: "M16", bolt_hole_mm: 18.0, bolt_count: 4, unit_weight_kg: 6.6 },
    SightGlassSpec { standard: "NB/T 47017-2011", dn_mm: 100.0, rating: "PN1.0", od_mm: 200.0, bolt_circle_mm: 160.0, pipe_od_mm: 135.0, total_height_mm: 259.0, glass_dia_mm: 125.0, glass_thk_mm: 20.0, bolt_spec: "M16", bolt_hole_mm: 18.0, bolt_count: 8, unit_weight_kg: 11.2 },
    SightGlassSpec { standard: "NB/T 47017-2011", dn_mm: 125.0, rating: "PN1.0", od_mm: 220.0, bolt_circle_mm: 180.0, pipe_od_mm: 160.0, total_height_mm: 312.0, glass_dia_mm: 150.0, glass_thk_mm: 22.0, bolt_spec: "M16", bolt_hole_mm: 18.0, bolt_count: 8, unit_weight_kg: 15.5 },
    SightGlassSpec { standard: "NB/T 47017-2011", dn_mm: 150.0, rating: "PN1.0", od_mm: 250.0, bolt_circle_mm: 210.0, pipe_od_mm: 185.0, total_height_mm: 312.0, glass_dia_mm: 175.0, glass_thk_mm: 25.0, bolt_spec: "M16", bolt_hole_mm: 18.0, bolt_count: 8, unit_weight_kg: 20.4 },
    SightGlassSpec { standard: "NB/T 47017-2011", dn_mm: 200.0, rating: "PN1.0", od_mm: 315.0, bolt_circle_mm: 270.0, pipe_od_mm: 240.0, total_height_mm: 378.0, glass_dia_mm: 225.0, glass_thk_mm: 30.0, bolt_spec: "M20", bolt_hole_mm: 22.0, bolt_count: 8, unit_weight_kg: 36.8 },
    // ── NB/T 47017-2011 压力容器视镜（PN1.6）──
    SightGlassSpec { standard: "NB/T 47017-2011", dn_mm: 50.0, rating: "PN1.6", od_mm: 125.0, bolt_circle_mm: 95.0, pipe_od_mm: 80.0, total_height_mm: 182.0, glass_dia_mm: 65.0, glass_thk_mm: 15.0, bolt_spec: "M12", bolt_hole_mm: 14.0, bolt_count: 4, unit_weight_kg: 3.9 },
    SightGlassSpec { standard: "NB/T 47017-2011", dn_mm: 80.0, rating: "PN1.6", od_mm: 175.0, bolt_circle_mm: 135.0, pipe_od_mm: 110.0, total_height_mm: 210.0, glass_dia_mm: 100.0, glass_thk_mm: 18.0, bolt_spec: "M16", bolt_hole_mm: 18.0, bolt_count: 8, unit_weight_kg: 7.8 },
    SightGlassSpec { standard: "NB/T 47017-2011", dn_mm: 100.0, rating: "PN1.6", od_mm: 210.0, bolt_circle_mm: 170.0, pipe_od_mm: 135.0, total_height_mm: 268.0, glass_dia_mm: 125.0, glass_thk_mm: 22.0, bolt_spec: "M16", bolt_hole_mm: 18.0, bolt_count: 8, unit_weight_kg: 13.4 },
    SightGlassSpec { standard: "NB/T 47017-2011", dn_mm: 125.0, rating: "PN1.6", od_mm: 240.0, bolt_circle_mm: 195.0, pipe_od_mm: 160.0, total_height_mm: 322.0, glass_dia_mm: 150.0, glass_thk_mm: 25.0, bolt_spec: "M20", bolt_hole_mm: 22.0, bolt_count: 8, unit_weight_kg: 19.2 },
    SightGlassSpec { standard: "NB/T 47017-2011", dn_mm: 150.0, rating: "PN1.6", od_mm: 270.0, bolt_circle_mm: 225.0, pipe_od_mm: 185.0, total_height_mm: 326.0, glass_dia_mm: 175.0, glass_thk_mm: 30.0, bolt_spec: "M20", bolt_hole_mm: 22.0, bolt_count: 8, unit_weight_kg: 25.8 },
    // ── NB/T 47017-2011 压力容器视镜（PN2.5）──
    SightGlassSpec { standard: "NB/T 47017-2011", dn_mm: 50.0, rating: "PN2.5", od_mm: 135.0, bolt_circle_mm: 100.0, pipe_od_mm: 80.0, total_height_mm: 188.0, glass_dia_mm: 65.0, glass_thk_mm: 18.0, bolt_spec: "M16", bolt_hole_mm: 18.0, bolt_count: 4, unit_weight_kg: 4.8 },
    SightGlassSpec { standard: "NB/T 47017-2011", dn_mm: 80.0, rating: "PN2.5", od_mm: 185.0, bolt_circle_mm: 145.0, pipe_od_mm: 110.0, total_height_mm: 218.0, glass_dia_mm: 100.0, glass_thk_mm: 22.0, bolt_spec: "M16", bolt_hole_mm: 18.0, bolt_count: 8, unit_weight_kg: 9.6 },
    SightGlassSpec { standard: "NB/T 47017-2011", dn_mm: 100.0, rating: "PN2.5", od_mm: 225.0, bolt_circle_mm: 180.0, pipe_od_mm: 135.0, total_height_mm: 278.0, glass_dia_mm: 125.0, glass_thk_mm: 25.0, bolt_spec: "M20", bolt_hole_mm: 22.0, bolt_count: 8, unit_weight_kg: 16.5 },
    SightGlassSpec { standard: "NB/T 47017-2011", dn_mm: 125.0, rating: "PN2.5", od_mm: 260.0, bolt_circle_mm: 210.0, pipe_od_mm: 160.0, total_height_mm: 334.0, glass_dia_mm: 150.0, glass_thk_mm: 30.0, bolt_spec: "M20", bolt_hole_mm: 22.0, bolt_count: 8, unit_weight_kg: 24.0 },
];

/// 按标准号（`NB/T 47017`）、DN 与压力等级查询视镜完整尺寸与单重。
pub fn find_sight_glass_spec(_standard: &str, dn_mm: f64, rating: &str) -> Option<SightGlassSpec> {
    let rat_norm = rating.trim().to_ascii_uppercase().replace(' ', "");
    let rat_nb = match rat_norm.as_str() {
        "PN6" | "0.6" => "PN0.6",
        "PN10" | "1.0" => "PN1.0",
        "PN16" | "1.6" => "PN1.6",
        "PN25" | "2.5" => "PN2.5",
        "" => "PN0.6",
        other => other,
    };
    SIGHT_GLASS_SPECS
        .iter()
        .find(|r| r.rating == rat_nb && (r.dn_mm - dn_mm).abs() < 1e-6)
        .copied()
}

