//! 人孔与手孔标准（HG/T 21515~21527-2014 / HG/T 21528~21535-2014 / NB/T 47021-2012）。
//!
//! 全部尺寸表均对照正式化工行业标准 HG/T 21515~21527-2014 表 2.0.3 原文逐项核定。

use super::pipe_flange::{facing_dims, flange_dims_by_type};
use super::vessel_flange::vessel_flange_dims;
pub use crate::standards::data::parts_ext_data::handhole_dims;

/// HG/T 21515~21527-2014 / NB/T 47021-2012 标准人孔 1:1 精确尺寸表（含回转盖、吊盖与快开附属件参数）。
#[derive(Debug, Clone, Copy)]
pub struct ManholeDims {
    pub pipe_od_mm: f64,
    pub flange_od_mm: f64,
    pub flange_thk_mm: f64,
    /// 人孔盖厚度：对带 RF 突面的 HG/T 21516~21524 为扣除 `manhole_rf_dims` 2.0 mm 突面后的净底板厚（建模叠加后总厚与标准盲板一致）；
    /// 对 HG/T 21527 回转拱盖为盖法兰环厚（上方再按 `R = DN` 叠加球冠拱盖）。
    pub cover_thk_mm: f64,
    pub bolt_circle_mm: f64,
    pub bolt_hole_mm: f64,
    pub bolt_count: u32,
    pub bolt_dia_mm: f64,
    pub bolt_len_mm: f64,
    /// 回转/吊柱中心距 A（21525 为立柱半距 A/2）
    pub hinge_a_mm: f64,
    /// 把手间距 B（21525 为手柄长 L1；水平吊盖 21522/21523/21524 无把手为 0）
    pub handle_b_mm: f64,
    /// 回转铰链跨距 L / 吊柱套筒高（垂直吊盖 200、水平吊盖 130）/ 21525 横梁长 L
    pub hinge_span_l_mm: f64,
    /// 铰链销径 d / 吊盖转臂管径 d（或 d0）
    pub hinge_pin_d_mm: f64,
    /// true = 垂直/水平吊盖人孔（HG/T 21519~21524），false = 回转盖/常压/快开人孔
    #[allow(dead_code)]
    pub is_davit_hang: bool,
    /// 垂直吊盖吊柱总高 H3（21519/21520/21521）或水平吊盖吊臂高 H2（21522/21523/21524）或 21525 总高 H2
    pub davit_h3_mm: f64,
    /// 椭圆形人孔短轴尺寸 `(pipe_od_short_mm, flange_od_short_mm, bolt_circle_short_mm)`（仅 HG/T 21526-2014 有值，其余圆形人孔/手孔为 `None`）
    pub ellipse_short_mm: Option<(f64, f64, f64)>,
}

pub fn manhole_dims(standard: &str, dn: f64, rating: &str) -> ManholeDims {
    let orig_u = standard.to_ascii_uppercase();
    let rat_u = rating.to_ascii_uppercase();

    // HG/T 21528~21535-2014 钢制手孔（DN150 / DN250）
    if orig_u.contains("21528")
        || orig_u.contains("21529")
        || orig_u.contains("21530")
        || orig_u.contains("21531")
        || orig_u.contains("21532")
        || orig_u.contains("21533")
        || orig_u.contains("21534")
        || orig_u.contains("21535")
        || dn <= 260.0
    {
        let hh = crate::standards::data::parts_ext_data::handhole_dims(standard, dn, rating);
        // 严格按 HG/T 21528~21535-2014 原表区分铰链距 A、把手偏心距 B 与铰链跨距 L：
        // - 21532（回转盖带颈对焊手孔）：DN250 PN40 A=255, B=120 / PN63 A=270, B=140，L=200，d=16
        // - 21535（回转盖快开手孔）：DN150 A=140 / DN250 A=205，侧缘把手
        // - 21534（旋柄快开手孔）：DN150 A=235(半距117.5), L=277, L1=220, H2=170 / DN250 A=360(半距180), L=415, L1=350, H2=227
        // - 21528/21529/21530/21531（无铰链普通手孔）与 21533（常压快开手孔）：铰链距 A=0
        let (hinge_a, handle_b, hinge_span, hinge_pin, davit_h) = if orig_u.contains("21532") {
            if rat_u.contains("63") {
                (270.0, 140.0, 200.0, 16.0, 0.0)
            } else {
                (255.0, 120.0, 200.0, 16.0, 0.0)
            }
        } else if orig_u.contains("21535") {
            if dn >= 200.0 {
                (205.0, 160.0, 60.0, 16.0, 0.0)
            } else {
                (140.0, 120.0, 60.0, 16.0, 0.0)
            }
        } else if orig_u.contains("21534") {
            if dn >= 200.0 {
                (180.0, 350.0, 415.0, 16.0, 227.0)
            } else {
                (117.5, 220.0, 277.0, 14.0, 170.0)
            }
        } else {
            (0.0, 0.0, 0.0, 0.0, 0.0)
        };
        return ManholeDims {
            pipe_od_mm: hh.pipe_od_mm,
            flange_od_mm: hh.flange_od_mm,
            flange_thk_mm: hh.flange_thk_mm,
            cover_thk_mm: hh.cover_thk_mm,
            bolt_circle_mm: hh.bolt_circle_mm,
            bolt_hole_mm: hh.bolt_hole_mm,
            bolt_count: hh.bolt_count,
            bolt_dia_mm: hh.bolt_dia_mm,
            bolt_len_mm: hh.bolt_len_mm,
            hinge_a_mm: hinge_a,
            handle_b_mm: handle_b,
            hinge_span_l_mm: hinge_span,
            hinge_pin_d_mm: hinge_pin,
            is_davit_hang: false,
            davit_h3_mm: davit_h,
            ellipse_short_mm: None,
        };
    }

    // HG/T 21515-2014 常压人孔（表 2.0.3，FF 全平面，M16 六角头螺栓，双把手无铰链）
    if orig_u.contains("21515") {
        let (od, fd, ft, ct, bc, bh, bn, bd, bl, hb) = if dn >= 580.0 {
            (630.0, 720.0, 16.0, 12.0, 685.0, 18.0, 24, 16.0, 55.0, 300.0)
        } else if dn >= 480.0 {
            (530.0, 620.0, 14.0, 10.0, 585.0, 18.0, 20, 16.0, 50.0, 300.0)
        } else if dn >= 430.0 {
            (480.0, 570.0, 14.0, 10.0, 535.0, 18.0, 20, 16.0, 50.0, 250.0)
        } else {
            (426.0, 515.0, 14.0, 10.0, 480.0, 18.0, 16, 16.0, 50.0, 250.0)
        };
        return ManholeDims {
            pipe_od_mm: od,
            flange_od_mm: fd,
            flange_thk_mm: ft,
            cover_thk_mm: ct,
            bolt_circle_mm: bc,
            bolt_hole_mm: bh,
            bolt_count: bn,
            bolt_dia_mm: bd,
            bolt_len_mm: bl,
            hinge_a_mm: 0.0,
            handle_b_mm: hb,
            hinge_span_l_mm: 0.0,
            hinge_pin_d_mm: 0.0,
            is_davit_hang: false,
            davit_h3_mm: 0.0,
            ellipse_short_mm: None,
        };
    }

    // HG/T 21525-2014 常压旋柄快开人孔（表 2.0.3，DN400/450/500，GF 槽平面，Tr50×8 丝杠）
    if orig_u.contains("21525") {
        // (od, D, flange_ring_thk, cover_b, A/2, L1_handle, L_yoke, H2)
        let (od, fd, ft, ct, half_a, l1_handle, l_yoke, h2) = if dn >= 480.0 {
            (516.0, 560.0, 18.0, 16.0, 320.0, 660.0, 710.0, 354.0)
        } else if dn >= 430.0 {
            (466.0, 510.0, 16.0, 14.0, 295.0, 550.0, 660.0, 342.0)
        } else {
            (416.0, 460.0, 16.0, 14.0, 270.0, 500.0, 610.0, 342.0)
        };
        return ManholeDims {
            pipe_od_mm: od,
            flange_od_mm: fd,
            flange_thk_mm: ft,
            cover_thk_mm: ct,
            bolt_circle_mm: 0.0,
            bolt_hole_mm: 0.0,
            bolt_count: 0,
            bolt_dia_mm: 0.0,
            bolt_len_mm: 0.0,
            hinge_a_mm: half_a,
            handle_b_mm: l1_handle,
            hinge_span_l_mm: l_yoke,
            hinge_pin_d_mm: 24.0,
            is_davit_hang: false,
            davit_h3_mm: h2,
            ellipse_short_mm: None,
        };
    }

    // HG/T 21526-2014 椭圆形回转盖快开人孔（图 2.0.1 / 表 2.0.2~2.0.3，450×350，PN6，FS 平面，8×M24×120 活节螺栓）
    if orig_u.contains("21526") {
        return ManholeDims {
            pipe_od_mm: 482.0, // 长轴外径 450 + 2×16 = 482（短轴外径 350 + 2×16 = 382）
            flange_od_mm: 560.0,
            flange_thk_mm: 22.0,
            cover_thk_mm: 25.0,
            bolt_circle_mm: 520.0,
            bolt_hole_mm: 26.0,
            bolt_count: 8,
            bolt_dia_mm: 24.0,
            bolt_len_mm: 120.0,
            hinge_a_mm: 255.0,
            handle_b_mm: 160.0,
            hinge_span_l_mm: 60.0,
            hinge_pin_d_mm: 20.0,
            is_davit_hang: false,
            davit_h3_mm: 0.0,
            ellipse_short_mm: Some((382.0, 460.0, 420.0)),
        };
    }

    // HG/T 21527-2014 回转拱盖快开人孔（表 2.0.3，DN400/450/500，PN6，FS/TG，M27 活节螺栓）
    if orig_u.contains("21527") {
        let (od, fd, ft, ct, bc, bh, bn, bd, bl, ha) = if dn >= 480.0 {
            (516.0, 680.0, 28.0, 36.0, 630.0, 30.0, 10, 27.0, 150.0, 350.0)
        } else if dn >= 430.0 {
            (466.0, 630.0, 26.0, 34.0, 580.0, 30.0, 8, 27.0, 145.0, 325.0)
        } else {
            (416.0, 580.0, 24.0, 32.0, 530.0, 30.0, 6, 27.0, 140.0, 300.0)
        };
        return ManholeDims {
            pipe_od_mm: od,
            flange_od_mm: fd,
            flange_thk_mm: ft,
            cover_thk_mm: ct,
            bolt_circle_mm: bc,
            bolt_hole_mm: bh,
            bolt_count: bn,
            bolt_dia_mm: bd,
            bolt_len_mm: bl,
            hinge_a_mm: ha,
            handle_b_mm: 160.0,
            hinge_span_l_mm: 60.0,
            hinge_pin_d_mm: 20.0,
            is_davit_hang: false,
            davit_h3_mm: 0.0,
            ellipse_short_mm: None,
        };
    }

    // NB/T 47021-2012 甲型平焊容器法兰人孔（按压力等级 PN2.5/6/10/16 动态查容器法兰表）
    if orig_u.contains("47021") {
        let pn_mpa = if rat_u.contains("2.5") || rat_u.contains("0.25") {
            0.25
        } else if rat_u.contains("PN6") || rat_u.contains("0.6") {
            0.6
        } else if rat_u.contains("PN10") || rat_u.contains("1.0") {
            1.0
        } else {
            1.6
        };
        let dn_key = if dn >= 580.0 {
            600.0
        } else if dn >= 480.0 {
            500.0
        } else {
            450.0
        };
        let (ha, hb, hl, hd) = if dn_key >= 580.0 {
            (410.0, 225.0, 300.0, 20.0)
        } else if dn_key >= 480.0 {
            (355.0, 175.0, 250.0, 20.0)
        } else {
            (330.0, 150.0, 200.0, 20.0)
        };
        if let Some(vf) = vessel_flange_dims("NB/T 47021-2012", pn_mpa, dn_key)
            .or_else(|| vessel_flange_dims("NB/T 47021-2012", 1.6, dn_key))
        {
            // 按 NB/T 47021-2012 螺栓孔径反推标准螺栓公称直径（避免 M24/M27 被误判成 M20）
            let bolt_dia = if vf.bolt_hole_mm <= 19.0 {
                16.0
            } else if vf.bolt_hole_mm <= 23.0 {
                20.0
            } else if vf.bolt_hole_mm <= 27.0 {
                24.0
            } else if vf.bolt_hole_mm <= 31.0 {
                27.0
            } else {
                30.0
            };
            // 按 GB/T 150.3-2024 螺栓法兰平盖公式估算（K=0.30, 保守 [σ]=150 MPa, 含 2 mm 腐蚀裕量），且不薄于法兰环厚
            let cover_calc = (dn_key * (0.30 * pn_mpa / 150.0).sqrt()).ceil() + 2.0;
            let cover_thk = cover_calc.max(vf.thickness_mm).max(22.0);
            let bolt_len =
                ((vf.thickness_mm + cover_thk + 2.0 * bolt_dia + 25.0) / 5.0).ceil() * 5.0;
            // 容器法兰以筒节内径 DN 为基准，默认取常规人孔筒节壁厚 10 mm（即外径 DN + 20 mm）
            return ManholeDims {
                pipe_od_mm: dn_key + 20.0,
                flange_od_mm: vf.od_mm,
                flange_thk_mm: vf.thickness_mm,
                cover_thk_mm: cover_thk,
                bolt_circle_mm: vf.bolt_circle_mm,
                bolt_hole_mm: vf.bolt_hole_mm,
                bolt_count: vf.bolt_count,
                bolt_dia_mm: bolt_dia,
                bolt_len_mm: bolt_len,
                hinge_a_mm: ha,
                handle_b_mm: hb,
                hinge_span_l_mm: hl,
                hinge_pin_d_mm: hd,
                is_davit_hang: false,
                davit_h3_mm: 0.0,
                ellipse_short_mm: None,
            };
        }
    }

    // HG/T 21516-2014 回转盖板式平焊法兰人孔（表 2.0.3，PN6，RF，DN400/450/500/600）
    if orig_u.contains("21516") {
        let (od, fd, ft, ct, bc, bh, bn, bd, bl, ha, hb, hl, hd) = if dn >= 580.0 {
            (
                630.0, 755.0, 32.0, 28.0, 705.0, 26.0, 20, 24.0, 135.0, 410.0, 225.0, 300.0, 20.0,
            )
        } else if dn >= 480.0 {
            (
                530.0, 645.0, 30.0, 22.0, 600.0, 22.0, 20, 20.0, 120.0, 355.0, 175.0, 250.0, 20.0,
            )
        } else if dn >= 430.0 {
            (
                480.0, 595.0, 30.0, 22.0, 550.0, 22.0, 16, 20.0, 120.0, 330.0, 150.0, 200.0, 20.0,
            )
        } else {
            (
                426.0, 540.0, 28.0, 20.0, 495.0, 22.0, 16, 20.0, 115.0, 300.0, 125.0, 200.0, 20.0,
            )
        };
        return ManholeDims {
            pipe_od_mm: od,
            flange_od_mm: fd,
            flange_thk_mm: ft,
            cover_thk_mm: ct,
            bolt_circle_mm: bc,
            bolt_hole_mm: bh,
            bolt_count: bn,
            bolt_dia_mm: bd,
            bolt_len_mm: bl,
            hinge_a_mm: ha,
            handle_b_mm: hb,
            hinge_span_l_mm: hl,
            hinge_pin_d_mm: hd,
            is_davit_hang: false,
            davit_h3_mm: 0.0,
            ellipse_short_mm: None,
        };
    }

    // HG/T 21519-2014 垂直吊盖板式平焊法兰人孔（表 2.0.3，PN6，RF，DN450/500/600）
    if orig_u.contains("21519") {
        let (od, fd, ft, ct, bc, bh, bn, bd, bl, ha, hb, h3) = if dn >= 580.0 {
            (
                630.0, 755.0, 32.0, 28.0, 705.0, 26.0, 20, 24.0, 135.0, 430.0, 400.0, 548.0,
            )
        } else if dn >= 480.0 {
            (
                530.0, 645.0, 30.0, 22.0, 600.0, 22.0, 20, 20.0, 120.0, 375.0, 300.0, 493.0,
            )
        } else {
            (
                480.0, 595.0, 30.0, 22.0, 550.0, 22.0, 16, 20.0, 120.0, 350.0, 250.0, 468.0,
            )
        };
        return ManholeDims {
            pipe_od_mm: od,
            flange_od_mm: fd,
            flange_thk_mm: ft,
            cover_thk_mm: ct,
            bolt_circle_mm: bc,
            bolt_hole_mm: bh,
            bolt_count: bn,
            bolt_dia_mm: bd,
            bolt_len_mm: bl,
            hinge_a_mm: ha,
            handle_b_mm: hb,
            hinge_span_l_mm: 200.0,
            hinge_pin_d_mm: 36.0,
            is_davit_hang: true,
            davit_h3_mm: h3,
            ellipse_short_mm: None,
        };
    }

    // HG/T 21522-2014 水平吊盖板式平焊法兰人孔（表 2.0.3，PN6，RF，DN450/500/600）
    if orig_u.contains("21522") {
        let (od, fd, ft, ct, bc, bh, bn, bd, bl, ha, h2) = if dn >= 580.0 {
            (
                630.0, 755.0, 32.0, 28.0, 705.0, 26.0, 20, 24.0, 135.0, 420.0, 200.0,
            )
        } else if dn >= 480.0 {
            (
                530.0, 645.0, 30.0, 22.0, 600.0, 22.0, 20, 20.0, 120.0, 370.0, 194.0,
            )
        } else {
            (
                480.0, 595.0, 30.0, 22.0, 550.0, 22.0, 16, 20.0, 120.0, 340.0, 194.0,
            )
        };
        return ManholeDims {
            pipe_od_mm: od,
            flange_od_mm: fd,
            flange_thk_mm: ft,
            cover_thk_mm: ct,
            bolt_circle_mm: bc,
            bolt_hole_mm: bh,
            bolt_count: bn,
            bolt_dia_mm: bd,
            bolt_len_mm: bl,
            hinge_a_mm: ha,
            handle_b_mm: 0.0,
            hinge_span_l_mm: 130.0,
            hinge_pin_d_mm: 36.0,
            is_davit_hang: true,
            davit_h3_mm: h2,
            ellipse_short_mm: None,
        };
    }

    // HG/T 21517-2014 回转盖带颈平焊法兰人孔（表 2.0.3，PN10/PN16，DN400/450/500/600）
    if orig_u.contains("21517") {
        let is_pn10 = rat_u.contains("PN10") || rat_u.contains("1.0");
        let (od, fd, ft, ct, bc, bh, bn, bd, bl, ha, hb, hl, hd) = if is_pn10 {
            if dn >= 580.0 {
                (
                    630.0, 780.0, 28.0, 32.0, 725.0, 30.0, 20, 27.0, 130.0, 420.0, 225.0, 350.0,
                    24.0,
                )
            } else if dn >= 480.0 {
                (
                    530.0, 670.0, 28.0, 26.0, 620.0, 26.0, 20, 24.0, 125.0, 365.0, 175.0, 250.0,
                    24.0,
                )
            } else if dn >= 430.0 {
                (
                    480.0, 615.0, 28.0, 26.0, 565.0, 26.0, 20, 24.0, 125.0, 340.0, 150.0, 250.0,
                    20.0,
                )
            } else {
                (
                    426.0, 565.0, 26.0, 24.0, 515.0, 26.0, 16, 24.0, 120.0, 315.0, 125.0, 200.0,
                    20.0,
                )
            }
        } else {
            // PN16
            if dn >= 580.0 {
                (
                    630.0, 840.0, 54.0, 52.0, 770.0, 36.0, 20, 33.0, 200.0, 450.0, 250.0, 350.0,
                    30.0,
                )
            } else if dn >= 480.0 {
                (
                    530.0, 715.0, 44.0, 42.0, 650.0, 33.0, 20, 30.0, 170.0, 390.0, 200.0, 300.0,
                    24.0,
                )
            } else if dn >= 430.0 {
                (
                    480.0, 640.0, 40.0, 38.0, 585.0, 30.0, 20, 27.0, 155.0, 350.0, 175.0, 250.0,
                    24.0,
                )
            } else {
                (
                    426.0, 580.0, 32.0, 30.0, 525.0, 30.0, 16, 27.0, 140.0, 320.0, 150.0, 200.0,
                    24.0,
                )
            }
        };
        return ManholeDims {
            pipe_od_mm: od,
            flange_od_mm: fd,
            flange_thk_mm: ft,
            cover_thk_mm: ct,
            bolt_circle_mm: bc,
            bolt_hole_mm: bh,
            bolt_count: bn,
            bolt_dia_mm: bd,
            bolt_len_mm: bl,
            hinge_a_mm: ha,
            handle_b_mm: hb,
            hinge_span_l_mm: hl,
            hinge_pin_d_mm: hd,
            is_davit_hang: false,
            davit_h3_mm: 0.0,
            ellipse_short_mm: None,
        };
    }

    // HG/T 21520-2014 垂直吊盖带颈平焊法兰人孔（表 2.0.3，PN10/PN16，DN450/500/600）
    if orig_u.contains("21520") {
        let is_pn10 = rat_u.contains("PN10") || rat_u.contains("1.0");
        let (od, fd, ft, ct, bc, bh, bn, bd, bl, ha, hb, h3, d0) = if is_pn10 {
            if dn >= 580.0 {
                (
                    630.0, 780.0, 28.0, 32.0, 725.0, 30.0, 20, 27.0, 130.0, 440.0, 400.0, 560.0,
                    36.0,
                )
            } else if dn >= 480.0 {
                (
                    530.0, 670.0, 28.0, 26.0, 620.0, 26.0, 20, 24.0, 125.0, 385.0, 300.0, 505.0,
                    36.0,
                )
            } else {
                (
                    480.0, 615.0, 28.0, 26.0, 565.0, 26.0, 20, 24.0, 125.0, 360.0, 250.0, 478.0,
                    36.0,
                )
            }
        } else {
            // PN16
            if dn >= 580.0 {
                (
                    630.0, 840.0, 54.0, 52.0, 770.0, 36.0, 20, 33.0, 200.0, 475.0, 400.0, 590.0,
                    48.0,
                )
            } else if dn >= 480.0 {
                (
                    530.0, 715.0, 44.0, 42.0, 650.0, 33.0, 20, 30.0, 170.0, 410.0, 300.0, 528.0,
                    36.0,
                )
            } else {
                (
                    480.0, 640.0, 40.0, 38.0, 585.0, 30.0, 20, 27.0, 155.0, 370.0, 300.0, 490.0,
                    36.0,
                )
            }
        };
        return ManholeDims {
            pipe_od_mm: od,
            flange_od_mm: fd,
            flange_thk_mm: ft,
            cover_thk_mm: ct,
            bolt_circle_mm: bc,
            bolt_hole_mm: bh,
            bolt_count: bn,
            bolt_dia_mm: bd,
            bolt_len_mm: bl,
            hinge_a_mm: ha,
            handle_b_mm: hb,
            hinge_span_l_mm: 200.0,
            hinge_pin_d_mm: d0,
            is_davit_hang: true,
            davit_h3_mm: h3,
            ellipse_short_mm: None,
        };
    }

    // HG/T 21523-2014 水平吊盖带颈平焊法兰人孔（表 2.0.3，PN10/PN16，DN450/500/600）
    if orig_u.contains("21523") {
        let is_pn10 = rat_u.contains("PN10") || rat_u.contains("1.0");
        let (od, fd, ft, ct, bc, bh, bn, bd, bl, ha, h2, d0) = if is_pn10 {
            if dn >= 580.0 {
                (
                    630.0, 780.0, 28.0, 32.0, 725.0, 30.0, 20, 27.0, 130.0, 435.0, 204.0, 36.0,
                )
            } else if dn >= 480.0 {
                (
                    530.0, 670.0, 28.0, 26.0, 620.0, 26.0, 20, 24.0, 125.0, 380.0, 198.0, 36.0,
                )
            } else {
                (
                    480.0, 615.0, 28.0, 26.0, 565.0, 26.0, 20, 24.0, 125.0, 355.0, 198.0, 36.0,
                )
            }
        } else {
            // PN16
            if dn >= 580.0 {
                (
                    630.0, 840.0, 54.0, 52.0, 770.0, 36.0, 20, 33.0, 200.0, 470.0, 224.0, 48.0,
                )
            } else if dn >= 480.0 {
                (
                    530.0, 715.0, 44.0, 42.0, 650.0, 33.0, 20, 30.0, 170.0, 405.0, 214.0, 36.0,
                )
            } else {
                (
                    480.0, 640.0, 40.0, 38.0, 585.0, 30.0, 20, 27.0, 155.0, 365.0, 210.0, 36.0,
                )
            }
        };
        return ManholeDims {
            pipe_od_mm: od,
            flange_od_mm: fd,
            flange_thk_mm: ft,
            cover_thk_mm: ct,
            bolt_circle_mm: bc,
            bolt_hole_mm: bh,
            bolt_count: bn,
            bolt_dia_mm: bd,
            bolt_len_mm: bl,
            hinge_a_mm: ha,
            handle_b_mm: 0.0,
            hinge_span_l_mm: 130.0,
            hinge_pin_d_mm: d0,
            is_davit_hang: true,
            davit_h3_mm: h2,
            ellipse_short_mm: None,
        };
    }

    // HG/T 21521-2014 垂直吊盖带颈对焊法兰人孔（表 2.0.3，PN16/PN25/PN40，DN450/500/600）
    if orig_u.contains("21521") {
        let (od, fd, ft, ct, bc, bh, bn, bd, bl, ha, hb, h3, d0) = if rat_u.contains("40") {
            if dn >= 580.0 {
                (
                    630.0, 890.0, 72.0, 70.0, 795.0, 48.0, 20, 45.0, 260.0, 505.0, 400.0, 615.0,
                    48.0,
                )
            } else if dn >= 480.0 {
                (
                    530.0, 755.0, 57.0, 55.0, 670.0, 42.0, 20, 39.0, 215.0, 435.0, 400.0, 548.0,
                    48.0,
                )
            } else {
                (
                    480.0, 685.0, 57.0, 55.0, 610.0, 39.0, 20, 36.0, 205.0, 400.0, 300.0, 513.0,
                    48.0,
                )
            }
        } else if rat_u.contains("25") || rat_u.contains("300") {
            if dn >= 580.0 {
                (
                    630.0, 845.0, 58.0, 56.0, 770.0, 39.0, 20, 36.0, 205.0, 480.0, 400.0, 593.0,
                    48.0,
                )
            } else if dn >= 480.0 {
                (
                    530.0, 730.0, 48.0, 46.0, 660.0, 36.0, 20, 33.0, 185.0, 420.0, 300.0, 535.0,
                    48.0,
                )
            } else {
                (
                    480.0, 670.0, 46.0, 44.0, 600.0, 36.0, 20, 33.0, 180.0, 385.0, 300.0, 505.0,
                    36.0,
                )
            }
        } else {
            // PN16
            if dn >= 580.0 {
                (
                    630.0, 840.0, 54.0, 52.0, 770.0, 36.0, 20, 33.0, 200.0, 475.0, 400.0, 590.0,
                    48.0,
                )
            } else if dn >= 480.0 {
                (
                    530.0, 715.0, 44.0, 42.0, 650.0, 33.0, 20, 30.0, 170.0, 410.0, 300.0, 528.0,
                    36.0,
                )
            } else {
                (
                    480.0, 640.0, 40.0, 38.0, 585.0, 30.0, 20, 27.0, 155.0, 370.0, 300.0, 490.0,
                    36.0,
                )
            }
        };
        return ManholeDims {
            pipe_od_mm: od,
            flange_od_mm: fd,
            flange_thk_mm: ft,
            cover_thk_mm: ct,
            bolt_circle_mm: bc,
            bolt_hole_mm: bh,
            bolt_count: bn,
            bolt_dia_mm: bd,
            bolt_len_mm: bl,
            hinge_a_mm: ha,
            handle_b_mm: hb,
            hinge_span_l_mm: 200.0,
            hinge_pin_d_mm: d0,
            is_davit_hang: true,
            davit_h3_mm: h3,
            ellipse_short_mm: None,
        };
    }

    // HG/T 21524-2014 水平吊盖带颈对焊法兰人孔（表 2.0.3，PN16/PN25/PN40，DN450/500/600）
    if orig_u.contains("21524") {
        let (od, fd, ft, ct, bc, bh, bn, bd, bl, ha, h2, d0) = if rat_u.contains("40") {
            if dn >= 580.0 {
                (
                    630.0, 890.0, 72.0, 70.0, 795.0, 48.0, 20, 45.0, 260.0, 495.0, 242.0, 48.0,
                )
            } else if dn >= 480.0 {
                (
                    530.0, 755.0, 57.0, 55.0, 670.0, 42.0, 20, 39.0, 215.0, 430.0, 227.0, 48.0,
                )
            } else {
                (
                    480.0, 685.0, 57.0, 55.0, 610.0, 39.0, 20, 36.0, 205.0, 395.0, 227.0, 48.0,
                )
            }
        } else if rat_u.contains("25") || rat_u.contains("300") {
            if dn >= 580.0 {
                (
                    630.0, 845.0, 58.0, 56.0, 770.0, 39.0, 20, 36.0, 205.0, 475.0, 228.0, 48.0,
                )
            } else if dn >= 480.0 {
                (
                    530.0, 730.0, 48.0, 46.0, 660.0, 36.0, 20, 33.0, 185.0, 415.0, 218.0, 48.0,
                )
            } else {
                (
                    480.0, 670.0, 46.0, 44.0, 600.0, 36.0, 20, 33.0, 180.0, 380.0, 216.0, 36.0,
                )
            }
        } else {
            // PN16
            if dn >= 580.0 {
                (
                    630.0, 840.0, 54.0, 52.0, 770.0, 36.0, 20, 33.0, 200.0, 470.0, 224.0, 48.0,
                )
            } else if dn >= 480.0 {
                (
                    530.0, 715.0, 44.0, 42.0, 650.0, 33.0, 20, 30.0, 170.0, 405.0, 214.0, 36.0,
                )
            } else {
                (
                    480.0, 640.0, 40.0, 38.0, 585.0, 30.0, 20, 27.0, 155.0, 365.0, 210.0, 36.0,
                )
            }
        };
        return ManholeDims {
            pipe_od_mm: od,
            flange_od_mm: fd,
            flange_thk_mm: ft,
            cover_thk_mm: ct,
            bolt_circle_mm: bc,
            bolt_hole_mm: bh,
            bolt_count: bn,
            bolt_dia_mm: bd,
            bolt_len_mm: bl,
            hinge_a_mm: ha,
            handle_b_mm: 0.0,
            hinge_span_l_mm: 130.0,
            hinge_pin_d_mm: d0,
            is_davit_hang: true,
            davit_h3_mm: h2,
            ellipse_short_mm: None,
        };
    }

    // 默认：HG/T 21518-2014 回转盖带颈对焊法兰人孔（表 2.0.3，PN16/PN25/PN40/PN63）
    let is_pn63 = rat_u.contains("63");
    let is_pn40 = rat_u.contains("40");
    let is_pn25 = rat_u.contains("25") || rat_u.contains("300");

    let (od, fd, ft, ct, bc, bh, bn, bd, bl, ha, hb, hl, hd) = if is_pn63 {
        // HG/T 21518-2014 表 2.0.3 PN63 DN(400)
        (
            426.0, 670.0, 60.0, 58.0, 585.0, 42.0, 16, 39.0, 220.0, 385.0, 175.0, 250.0, 30.0,
        )
    } else if is_pn40 {
        // HG/T 21518-2014 表 2.0.3 PN40
        if dn >= 580.0 {
            (
                630.0, 890.0, 72.0, 70.0, 795.0, 48.0, 20, 45.0, 260.0, 485.0, 250.0, 350.0, 30.0,
            )
        } else if dn >= 480.0 {
            (
                530.0, 755.0, 57.0, 55.0, 670.0, 42.0, 20, 39.0, 215.0, 425.0, 225.0, 300.0, 30.0,
            )
        } else if dn >= 430.0 {
            (
                480.0, 685.0, 57.0, 55.0, 610.0, 39.0, 20, 36.0, 205.0, 390.0, 175.0, 250.0, 30.0,
            )
        } else {
            (
                426.0, 660.0, 50.0, 48.0, 585.0, 39.0, 16, 36.0, 190.0, 375.0, 175.0, 250.0, 24.0,
            )
        }
    } else if is_pn25 {
        // HG/T 21518-2014 表 2.0.3 PN25
        if dn >= 580.0 {
            (
                630.0, 845.0, 58.0, 56.0, 770.0, 39.0, 20, 36.0, 205.0, 460.0, 250.0, 350.0, 30.0,
            )
        } else if dn >= 480.0 {
            (
                530.0, 730.0, 48.0, 46.0, 660.0, 36.0, 20, 33.0, 185.0, 405.0, 200.0, 300.0, 30.0,
            )
        } else if dn >= 430.0 {
            (
                480.0, 670.0, 46.0, 44.0, 600.0, 36.0, 20, 33.0, 180.0, 375.0, 175.0, 250.0, 24.0,
            )
        } else {
            (
                426.0, 620.0, 40.0, 38.0, 550.0, 36.0, 16, 33.0, 170.0, 350.0, 150.0, 250.0, 24.0,
            )
        }
    } else {
        // HG/T 21518-2014 表 2.0.3 PN16（默认，含 Class 150 映射）
        if dn >= 580.0 {
            (
                630.0, 840.0, 54.0, 52.0, 770.0, 36.0, 20, 33.0, 200.0, 450.0, 250.0, 350.0, 30.0,
            )
        } else if dn >= 480.0 {
            (
                530.0, 715.0, 44.0, 42.0, 650.0, 33.0, 20, 30.0, 170.0, 390.0, 200.0, 300.0, 24.0,
            )
        } else {
            (
                480.0, 640.0, 40.0, 38.0, 585.0, 30.0, 20, 27.0, 155.0, 350.0, 175.0, 250.0, 24.0,
            )
        }
    };

    ManholeDims {
        pipe_od_mm: od,
        flange_od_mm: fd,
        flange_thk_mm: ft,
        cover_thk_mm: ct,
        bolt_circle_mm: bc,
        bolt_hole_mm: bh,
        bolt_count: bn,
        bolt_dia_mm: bd,
        bolt_len_mm: bl,
        hinge_a_mm: ha,
        handle_b_mm: hb,
        hinge_span_l_mm: hl,
        hinge_pin_d_mm: hd,
        is_davit_hang: false,
        davit_h3_mm: 0.0,
        ellipse_short_mm: None,
    }
}

/// HG/T 21515~21535-2014 人孔/手孔筒节标准壁厚 s 与高度 H1、H2（mm）。
///
/// 严格对照各标准表 2.0.3，不再对不同型式做别名混用。
pub fn manhole_std_neck(standard: &str, dn: f64, rating: &str) -> Option<(f64, f64, f64)> {
    let orig_u = standard.to_ascii_uppercase();
    let rat_u = rating.to_ascii_uppercase().replace(' ', "");
    let dn_i = dn.round() as i64;

    if orig_u.contains("21515") {
        // HG/T 21515-2014 表 2.0.3 常压人孔
        return match dn_i {
            400 => Some((6.0, 150.0, 90.0)),
            450 => Some((6.0, 160.0, 90.0)),
            500 => Some((6.0, 160.0, 90.0)),
            600 => Some((6.0, 180.0, 92.0)),
            _ => None,
        };
    }
    if orig_u.contains("21516") {
        // HG/T 21516-2014 表 2.0.3 回转盖板式平焊法兰人孔（PN6）
        if rat_u != "PN6" {
            return None;
        }
        return match dn_i {
            400 => Some((6.0, 210.0, 102.0)),
            450 => Some((6.0, 220.0, 104.0)),
            500 => Some((6.0, 230.0, 104.0)),
            600 => Some((6.0, 240.0, 110.0)),
            _ => None,
        };
    }
    if orig_u.contains("21517") {
        // HG/T 21517-2014 表 2.0.3 回转盖带颈平焊法兰人孔（PN10/PN16）
        let pn10 = rat_u.contains("10");
        let pn16 = rat_u.contains("16");
        return match (dn_i, pn10, pn16) {
            (400, true, false) => Some((8.0, 220.0, 106.0)),
            (450, true, false) => Some((8.0, 230.0, 108.0)),
            (500, true, false) => Some((8.0, 250.0, 108.0)),
            (600, true, false) => Some((8.0, 270.0, 114.0)),
            (400, false, true) => Some((10.0, 230.0, 112.0)),
            (450, false, true) => Some((10.0, 240.0, 120.0)),
            (500, false, true) => Some((10.0, 260.0, 124.0)),
            (600, false, true) => Some((10.0, 280.0, 134.0)),
            _ => None,
        };
    }
    if orig_u.contains("21518") {
        // HG/T 21518-2014 表 2.0.3 回转盖带颈对焊法兰人孔（PN16/PN25/PN40/PN63）
        let pn63 = rat_u.contains("63");
        let pn40 = rat_u.contains("40");
        let pn25 = rat_u.contains("25") || rat_u.contains("300");
        let pn16 = rat_u.contains("16") || rat_u.contains("150");
        return match (dn_i, pn16, pn25, pn40, pn63) {
            (450, true, false, false, false) => Some((10.0, 240.0, 120.0)),
            (500, true, false, false, false) => Some((12.0, 260.0, 124.0)),
            (600, true, false, false, false) => Some((12.0, 280.0, 134.0)),
            (400, false, true, false, false) => Some((12.0, 240.0, 120.0)),
            (450, false, true, false, false) => Some((12.0, 250.0, 126.0)),
            (500, false, true, false, false) => Some((12.0, 280.0, 128.0)),
            (600, false, true, false, false) => Some((12.0, 290.0, 138.0)),
            (400, false, false, true, false) => Some((14.0, 260.0, 130.0)),
            (450, false, false, true, false) => Some((14.0, 270.0, 137.0)),
            (500, false, false, true, false) => Some((14.0, 290.0, 137.0)),
            (600, false, false, true, false) => Some((16.0, 310.0, 152.0)),
            (400, false, false, false, true) => Some((18.0, 280.0, 140.0)),
            _ => None,
        };
    }
    if orig_u.contains("21519") {
        // HG/T 21519-2014 表 2.0.3 垂直吊盖板式平焊法兰人孔（PN6，DN450/500/600）
        if rat_u != "PN6" {
            return None;
        }
        return match dn_i {
            450 => Some((6.0, 220.0, 104.0)),
            500 => Some((6.0, 230.0, 104.0)),
            600 => Some((6.0, 240.0, 110.0)),
            _ => None,
        };
    }
    if orig_u.contains("21520") {
        // HG/T 21520-2014 表 2.0.3 垂直吊盖带颈平焊法兰人孔（PN10/PN16，DN450/500/600）
        let pn10 = rat_u.contains("10");
        let pn16 = rat_u.contains("16");
        return match (dn_i, pn10, pn16) {
            (450, true, false) => Some((8.0, 230.0, 108.0)),
            (500, true, false) => Some((8.0, 250.0, 108.0)),
            (600, true, false) => Some((8.0, 270.0, 114.0)),
            (450, false, true) => Some((10.0, 240.0, 120.0)),
            (500, false, true) => Some((10.0, 260.0, 124.0)),
            (600, false, true) => Some((10.0, 280.0, 134.0)),
            _ => None,
        };
    }
    if orig_u.contains("21521") {
        // HG/T 21521-2014 表 2.0.3 垂直吊盖带颈对焊法兰人孔（PN16/PN25/PN40）
        let pn40 = rat_u.contains("40");
        let pn25 = rat_u.contains("25") || rat_u.contains("300");
        return match (dn_i, pn40, pn25) {
            (450, false, false) => Some((10.0, 240.0, 120.0)),
            (500, false, false) => Some((12.0, 260.0, 124.0)),
            (600, false, false) => Some((12.0, 280.0, 134.0)),
            (450, false, true) => Some((12.0, 250.0, 126.0)),
            (500, false, true) => Some((12.0, 280.0, 128.0)),
            (600, false, true) => Some((12.0, 290.0, 138.0)),
            (450, true, false) => Some((14.0, 270.0, 137.0)),
            (500, true, false) => Some((14.0, 290.0, 137.0)),
            (600, true, false) => Some((16.0, 310.0, 152.0)),
            _ => None,
        };
    }
    if orig_u.contains("21522") {
        // HG/T 21522-2014 表 2.0.3 水平吊盖板式平焊法兰人孔（PN6，DN450/500/600）
        if rat_u != "PN6" {
            return None;
        }
        return match dn_i {
            450 => Some((6.0, 285.0, 194.0)),
            500 => Some((6.0, 295.0, 194.0)),
            600 => Some((6.0, 305.0, 200.0)),
            _ => None,
        };
    }
    if orig_u.contains("21523") {
        // HG/T 21523-2014 表 2.0.3 水平吊盖带颈平焊法兰人孔（PN10/PN16）
        let pn10 = rat_u.contains("10");
        let pn16 = rat_u.contains("16");
        return match (dn_i, pn10, pn16) {
            (450, true, false) => Some((8.0, 290.0, 198.0)),
            (500, true, false) => Some((8.0, 300.0, 198.0)),
            (600, true, false) => Some((8.0, 320.0, 204.0)),
            (450, false, true) => Some((10.0, 300.0, 210.0)),
            (500, false, true) => Some((10.0, 320.0, 214.0)),
            (600, false, true) => Some((10.0, 340.0, 224.0)),
            _ => None,
        };
    }
    if orig_u.contains("21524") {
        // HG/T 21524-2014 表 2.0.3 水平吊盖带颈对焊法兰人孔（PN16/PN25/PN40）
        let pn40 = rat_u.contains("40");
        let pn25 = rat_u.contains("25") || rat_u.contains("300");
        return match (dn_i, pn40, pn25) {
            (450, false, false) => Some((10.0, 300.0, 210.0)),
            (500, false, false) => Some((12.0, 320.0, 214.0)),
            (600, false, false) => Some((12.0, 340.0, 224.0)),
            (450, false, true) => Some((12.0, 320.0, 216.0)),
            (500, false, true) => Some((12.0, 350.0, 218.0)),
            (600, false, true) => Some((12.0, 360.0, 228.0)),
            (450, true, false) => Some((14.0, 340.0, 227.0)),
            (500, true, false) => Some((14.0, 360.0, 227.0)),
            (600, true, false) => Some((16.0, 380.0, 242.0)),
            _ => None,
        };
    }
    if orig_u.contains("21525") {
        // HG/T 21525-2014 表 2.0.3 常压旋柄快开人孔（s=8, H1=150/160/170, H2=342/342/354）
        return match dn_i {
            400 => Some((8.0, 150.0, 342.0)),
            450 => Some((8.0, 160.0, 342.0)),
            500 => Some((8.0, 170.0, 354.0)),
            _ => None,
        };
    }
    if orig_u.contains("21526") {
        // HG/T 21526-2014 图 2.0.1 椭圆形回转盖快开人孔（450×350，PN6，s=16, H1=200）
        if dn_i == 450 {
            return Some((16.0, 200.0, 100.0));
        }
        return None;
    }
    if orig_u.contains("21527") {
        // HG/T 21527-2014 表 2.0.3 回转拱盖快开人孔（s=8, H1=210/220/230）
        return match dn_i {
            400 => Some((8.0, 210.0, 110.0)),
            450 => Some((8.0, 220.0, 115.0)),
            500 => Some((8.0, 230.0, 120.0)),
            _ => None,
        };
    }

    let is_handhole_std = orig_u.contains("21528")
        || orig_u.contains("21529")
        || orig_u.contains("21530")
        || orig_u.contains("21531")
        || orig_u.contains("21532")
        || orig_u.contains("21533")
        || orig_u.contains("21534")
        || orig_u.contains("21535");
    if is_handhole_std {
        if !crate::standards::data::parts_ext_data::handhole_combo_ok(standard, dn, rating) {
            return None;
        }
        let hh = crate::standards::data::parts_ext_data::handhole_dims(standard, dn, rating);
        return Some((hh.pipe_wall_mm, hh.h1_mm, hh.h2_mm));
    }

    None
}

/// 带颈对焊（WN）与带颈平焊（SO）人孔/手孔的标准锥颈（轮毂）外径与高度（mm）。
/// 采用 HG/T 20592-2009 对应型式（WN/SO）与压力等级/DN 的法兰颈部表；
/// 板式平焊（PL）、常压、快开与甲型平焊人孔没有锥颈，返回 None。
pub fn manhole_hub_dims(
    standard: &str,
    dn: f64,
    rating: &str,
    pipe_od_mm: f64,
) -> Option<(f64, f64)> {
    let std_u = standard.to_ascii_uppercase();
    let ftype = if std_u.contains("21518")
        || std_u.contains("21521")
        || std_u.contains("21524")
        || std_u.contains("21531")
        || std_u.contains("21532")
    {
        "WN"
    } else if std_u.contains("21517")
        || std_u.contains("21520")
        || std_u.contains("21523")
        || std_u.contains("21530")
    {
        "SO"
    } else {
        return None;
    };
    let fd = flange_dims_by_type("HG/T 20592-2009", ftype, rating, dn, pipe_od_mm);
    if fd.hub_height_mm > 2.0 && fd.hub_od_mm > pipe_od_mm + 0.5 {
        Some((fd.hub_od_mm, fd.hub_height_mm))
    } else {
        None
    }
}

/// 人孔/手孔 RF 突面直径与突面高度（mm）。
/// 常压（21515/21528）、槽平面快开（21525/21533/21534）与 FS/TG 平面快开（21526/21527/21535）均无 RF 突面，返回 None。
pub fn manhole_rf_dims(standard: &str, dn: f64, rating: &str) -> Option<(f64, f64)> {
    let std_u = standard.to_ascii_uppercase();
    if std_u.contains("21515")
        || std_u.contains("21525")
        || std_u.contains("21526")
        || std_u.contains("21527")
        || std_u.contains("21528")
        || std_u.contains("21533")
        || std_u.contains("21534")
        || std_u.contains("21535")
    {
        return None;
    }
    let is_manhole = std_u.contains("21516")
        || std_u.contains("21517")
        || std_u.contains("21518")
        || std_u.contains("21519")
        || std_u.contains("21520")
        || std_u.contains("21521")
        || std_u.contains("21522")
        || std_u.contains("21523")
        || std_u.contains("21524")
        || std_u.contains("21529")
        || std_u.contains("21530")
        || std_u.contains("21531")
        || std_u.contains("21532");
    if !is_manhole {
        return None;
    }
    facing_dims(rating, dn).map(|(d, _, _)| (d, 2.0))
}

/// 按 HG/T 21515~21535-2014 / NB/T 47021-2012 返回标准默认密封面型式（单一真源）。
pub fn default_manhole_facing(standard: &str, rating: &str) -> &'static str {
    let u = standard.to_ascii_uppercase();
    if u.contains("21515") || u.contains("21528") {
        "FF"
    } else if u.contains("21525") || u.contains("21533") {
        "GF"
    } else if u.contains("21526") || u.contains("21527") || u.contains("21535") {
        "FS"
    } else if u.contains("21534") {
        "TG"
    } else if rating == "常压" {
        "FF"
    } else {
        "RF"
    }
}

/// 判断人孔/手孔标准是否支持 MFM（凹凸面）与 TG（榫槽面）密封面。
/// 仅带颈平焊与带颈对焊人孔/手孔（HG/T 21517/21518/21520/21521/21523/21524/21530/21531/21532）支持 RF/MFM/TG 切换。
pub fn manhole_supports_mfm_tg(standard: &str) -> bool {
    let u = standard.to_ascii_uppercase();
    u.contains("21517")
        || u.contains("21518")
        || u.contains("21520")
        || u.contains("21521")
        || u.contains("21523")
        || u.contains("21524")
        || u.contains("21530")
        || u.contains("21531")
        || u.contains("21532")
}

/// HG/T 21517/21518/21520/21521/21523/21524/21530/21531/21532-2014 非 RF 密封面（MFM 凹凸面 / TG 榫槽面）相对 RF 突面的尺寸修正量：
/// 返回 `(cover_b1_delta_mm, h2_delta_mm)`，原表 MFM/TG 盖净厚 b1 减 3.5 mm、H2 减 5.0 mm。
pub fn manhole_facing_delta_mm(facing: &str) -> (f64, f64) {
    let f = facing.trim().to_ascii_uppercase();
    if f.contains("MFM") || f.contains("TG") || f.contains("凹凸") || f.contains("榫槽") {
        (-3.5, -5.0)
    } else {
        (0.0, 0.0)
    }
}

/// 强类型人孔/手孔把手语义定义（彻底消除 `handle_b_mm` 在不同国标中“偏心距 / 双把手间距 / 旋柄长”的语义混用）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ManholeHandleSpec {
    /// 无盖面把手（如 HG/T 21522~21524 水平吊盖人孔、HG/T 21525 旋柄快开人孔）。
    None,
    /// 单只偏心 U 形把手（HG/T 21516~21518 / NB/T 47021 / 带铰链手孔）：
    /// `offset_b_mm` 为把手中心到人孔轴线的距离，`bar_len_mm` 为支腿中心距（标准 150 mm / 手孔 100 mm）。
    SingleFaceOffset {
        offset_b_mm: f64,
        bar_len_mm: f64,
        height_mm: f64,
        leg_r_mm: f64,
    },
    /// 双只对称 U 形把手（HG/T 21515 常压人孔、HG/T 21519~21521 垂直吊盖人孔）：
    /// `spacing_b_mm` 为两只把手中心间距（半距 `spacing_b_mm * 0.5`），各长 150 mm。
    DualFaceSymmetric {
        spacing_b_mm: f64,
        bar_len_mm: f64,
        height_mm: f64,
        leg_r_mm: f64,
    },
    /// 盖板侧缘水平 U 形把手（HG/T 21526 椭圆快开、HG/T 21527 拱盖快开）。
    SideEdge {
        bar_len_mm: f64,
        height_mm: f64,
        leg_r_mm: f64,
    },
}

/// 强类型人孔/手孔启闭机构语义定义（彻底消除 `hinge_a_mm`/`hinge_span_l_mm`/`davit_h3_mm` 的一字多义）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ManholeMechanismSpec {
    /// 无铰链/吊柱（HG/T 21515 常压人孔、无铰链手孔）。
    None,
    /// 4 耳板回转铰链（HG/T 21516/21517/21518、NB/T 47021）。
    FourLugSwingHinge {
        pin_center_a_mm: f64,
        span_l_mm: f64,
        pin_d_mm: f64,
    },
    /// 3 耳板紧凑铰链（HG/T 21526 椭圆快开、HG/T 21527 拱盖快开、带铰链手孔）。
    ThreeLugCompactHinge {
        pin_center_a_mm: f64,
        pin_d_mm: f64,
    },
    /// 两侧立柱 + 横梁 + 中央丝杠旋柄快开（HG/T 21525、HG/T 21534）。
    RotaryQuickYoke {
        half_post_a_mm: f64,
        yoke_len_mm: f64,
        crank_len_mm: f64,
        total_h2_mm: f64,
    },
    /// 垂直吊盖人孔（HG/T 21519/21520/21521）。
    VerticalDavit {
        center_a_mm: f64,
        sleeve_h_mm: f64,
        arm_d_mm: f64,
        total_h3_mm: f64,
    },
    /// 水平吊盖人孔（HG/T 21522/21523/21524）。
    HorizontalDavit {
        center_a_mm: f64,
        sleeve_h_mm: f64,
        arm_d_mm: f64,
        top_h2_mm: f64,
    },
}

/// 将标准号与 `ManholeDims` 解析为强类型启闭机构与把手契约，供建造器直接匹配消费。
pub fn manhole_attachment_specs(
    standard: &str,
    dn: f64,
    dims: &ManholeDims,
) -> (ManholeMechanismSpec, ManholeHandleSpec) {
    let u = standard.to_ascii_uppercase();
    let is_handhole = dn <= 260.0
        || u.contains("21528")
        || u.contains("21529")
        || u.contains("21530")
        || u.contains("21531")
        || u.contains("21532")
        || u.contains("21533")
        || u.contains("21534")
        || u.contains("21535");

    if u.contains("21515") {
        return (
            ManholeMechanismSpec::None,
            ManholeHandleSpec::DualFaceSymmetric {
                spacing_b_mm: dims.handle_b_mm.max(200.0),
                bar_len_mm: 150.0,
                height_mm: 68.0,
                leg_r_mm: 8.0,
            },
        );
    }
    if u.contains("21525") || u.contains("21534") {
        return (
            ManholeMechanismSpec::RotaryQuickYoke {
                half_post_a_mm: dims.hinge_a_mm,
                yoke_len_mm: dims.hinge_span_l_mm,
                crank_len_mm: dims.handle_b_mm,
                total_h2_mm: dims.davit_h3_mm,
            },
            ManholeHandleSpec::None,
        );
    }
    if u.contains("21526") || u.contains("21527") {
        return (
            ManholeMechanismSpec::ThreeLugCompactHinge {
                pin_center_a_mm: dims.hinge_a_mm,
                pin_d_mm: dims.hinge_pin_d_mm,
            },
            ManholeHandleSpec::SideEdge {
                bar_len_mm: 160.0,
                height_mm: 60.0,
                leg_r_mm: 8.0,
            },
        );
    }
    if u.contains("21519") || u.contains("21520") || u.contains("21521") {
        let handle = if dims.handle_b_mm > 10.0 {
            ManholeHandleSpec::DualFaceSymmetric {
                spacing_b_mm: dims.handle_b_mm,
                bar_len_mm: 150.0,
                height_mm: 70.0,
                leg_r_mm: 8.0,
            }
        } else {
            ManholeHandleSpec::None
        };
        return (
            ManholeMechanismSpec::VerticalDavit {
                center_a_mm: dims.hinge_a_mm,
                sleeve_h_mm: dims.hinge_span_l_mm.max(180.0),
                arm_d_mm: dims.hinge_pin_d_mm,
                total_h3_mm: dims.davit_h3_mm,
            },
            handle,
        );
    }
    if u.contains("21522") || u.contains("21523") || u.contains("21524") {
        return (
            ManholeMechanismSpec::HorizontalDavit {
                center_a_mm: dims.hinge_a_mm,
                sleeve_h_mm: dims.hinge_span_l_mm.max(120.0),
                arm_d_mm: dims.hinge_pin_d_mm,
                top_h2_mm: dims.davit_h3_mm,
            },
            ManholeHandleSpec::None,
        );
    }
    if is_handhole {
        // 严格按 HG/T 21528~21535-2014 原图区分手孔启闭机构与把手：
        // - 21532（回转盖带颈对焊手孔）：4 耳板回转铰链（L=200, d=16）+ 偏心 U 形把手
        // - 21535（回转盖快开手孔）：3 耳板紧凑铰链 + 盖板侧缘 U 形把手
        // - 21533（常压快开手孔）：压紧卡板 + 单活节螺栓快开，无三耳板铰链、无盖面 U 形把手
        // - 21528/21529/21530/21531（常压与法兰手孔）：无铰链，仅盖面居中单只 U 形提手把手（长 120 mm）
        if u.contains("21532") {
            return (
                ManholeMechanismSpec::FourLugSwingHinge {
                    pin_center_a_mm: dims.hinge_a_mm,
                    span_l_mm: dims.hinge_span_l_mm.max(200.0),
                    pin_d_mm: dims.hinge_pin_d_mm.max(16.0),
                },
                ManholeHandleSpec::SingleFaceOffset {
                    offset_b_mm: dims.handle_b_mm,
                    bar_len_mm: 120.0,
                    height_mm: 55.0,
                    leg_r_mm: 6.0,
                },
            );
        }
        if u.contains("21535") {
            return (
                ManholeMechanismSpec::ThreeLugCompactHinge {
                    pin_center_a_mm: dims.hinge_a_mm,
                    pin_d_mm: dims.hinge_pin_d_mm.max(16.0),
                },
                ManholeHandleSpec::SideEdge {
                    bar_len_mm: dims.handle_b_mm.max(120.0),
                    height_mm: 50.0,
                    leg_r_mm: 6.0,
                },
            );
        }
        if u.contains("21533") {
            return (ManholeMechanismSpec::None, ManholeHandleSpec::None);
        }
        return (
            ManholeMechanismSpec::None,
            ManholeHandleSpec::SingleFaceOffset {
                offset_b_mm: 0.0,
                bar_len_mm: 120.0,
                height_mm: 46.0,
                leg_r_mm: 6.0,
            },
        );
    }

    // 默认回转盖人孔（HG/T 21516/21517/21518、NB/T 47021）
    let handle = if dims.handle_b_mm > 10.0 {
        ManholeHandleSpec::SingleFaceOffset {
            offset_b_mm: dims.handle_b_mm,
            bar_len_mm: 150.0,
            height_mm: 70.0,
            leg_r_mm: 8.0,
        }
    } else {
        ManholeHandleSpec::None
    };
    (
        ManholeMechanismSpec::FourLugSwingHinge {
            pin_center_a_mm: dims.hinge_a_mm,
            span_l_mm: dims.hinge_span_l_mm,
            pin_d_mm: dims.hinge_pin_d_mm,
        },
        handle,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::cad_ops::{
        clear_radius_inside_bolt_circle, hex_nut_outer_radius_mm, safe_u_handle_center_offset,
    };

    #[test]
    fn strong_typed_manhole_specs_eliminate_field_ambiguity() {
        let d21518 = manhole_dims("HG/T 21518-2014", 500.0, "PN16");
        let (mech, handle) = manhole_attachment_specs("HG/T 21518-2014", 500.0, &d21518);
        assert!(matches!(
            mech,
            ManholeMechanismSpec::FourLugSwingHinge { .. }
        ));
        assert!(matches!(
            handle,
            ManholeHandleSpec::SingleFaceOffset {
                bar_len_mm,
                offset_b_mm,
                ..
            } if (bar_len_mm - 150.0).abs() < 1e-6 && (offset_b_mm - d21518.handle_b_mm).abs() < 1e-6
        ));

        let d21515 = manhole_dims("HG/T 21515-2014", 500.0, "PN6");
        let (m15, h15) = manhole_attachment_specs("HG/T 21515-2014", 500.0, &d21515);
        assert_eq!(m15, ManholeMechanismSpec::None);
        assert!(matches!(
            h15,
            ManholeHandleSpec::DualFaceSymmetric { bar_len_mm, .. } if (bar_len_mm - 150.0).abs() < 1e-6
        ));

        let d21522 = manhole_dims("HG/T 21522-2014", 500.0, "PN6");
        let (m22, h22) = manhole_attachment_specs("HG/T 21522-2014", 500.0, &d21522);
        assert!(matches!(m22, ManholeMechanismSpec::HorizontalDavit { .. }));
        assert_eq!(h22, ManholeHandleSpec::None);

        let d21525 = manhole_dims("HG/T 21525-2014", 500.0, "PN6");
        let (m25, h25) = manhole_attachment_specs("HG/T 21525-2014", 500.0, &d21525);
        assert!(matches!(m25, ManholeMechanismSpec::RotaryQuickYoke { .. }));
        assert_eq!(h25, ManholeHandleSpec::None);

        let d21526 = manhole_dims("HG/T 21526-2014", 450.0, "PN6");
        assert_eq!(d21526.ellipse_short_mm, Some((382.0, 460.0, 420.0)));

        let d21527 = manhole_dims("HG/T 21527-2014", 450.0, "PN6");
        assert_eq!(d21527.ellipse_short_mm, None);
        let (m27, h27) = manhole_attachment_specs("HG/T 21527-2014", 450.0, &d21527);
        assert!(matches!(
            m27,
            ManholeMechanismSpec::ThreeLugCompactHinge { .. }
        ));
        assert!(matches!(h27, ManholeHandleSpec::SideEdge { .. }));
    }

    #[test]
    fn all_face_handles_stay_clear_of_bolt_circle_and_hex_nuts() {
        let cases = [
            ("HG/T 21515-2014", 450.0, "PN6"),
            ("HG/T 21515-2014", 500.0, "PN6"),
            ("HG/T 21516-2014", 450.0, "PN6"),
            ("HG/T 21517-2014", 500.0, "PN10"),
            ("HG/T 21518-2014", 400.0, "PN63"),
            ("HG/T 21518-2014", 450.0, "PN40"),
            ("HG/T 21518-2014", 500.0, "PN40"),
            ("HG/T 21518-2014", 600.0, "PN40"),
            ("HG/T 21519-2014", 500.0, "PN6"),
            ("HG/T 21521-2014", 500.0, "PN40"),
            ("NB/T 47021-2012", 500.0, "PN16"),
        ];
        for (std_name, dn, pn) in cases {
            let d = manhole_dims(std_name, dn, pn);
            let (_, handle) = manhole_attachment_specs(std_name, dn, &d);
            let (desired, bar_len, leg_r) = match handle {
                ManholeHandleSpec::SingleFaceOffset {
                    offset_b_mm,
                    bar_len_mm,
                    leg_r_mm,
                    ..
                } => (offset_b_mm, bar_len_mm, leg_r_mm),
                ManholeHandleSpec::DualFaceSymmetric {
                    spacing_b_mm,
                    bar_len_mm,
                    leg_r_mm,
                    ..
                } => (spacing_b_mm * 0.5, bar_len_mm, leg_r_mm),
                _ => continue,
            };
            let safe_r = safe_u_handle_center_offset(
                desired,
                bar_len,
                leg_r,
                d.bolt_circle_mm,
                d.bolt_dia_mm,
                22.0,
            );
            let leg_outer_r = (safe_r * safe_r + (bar_len * 0.5).powi(2)).sqrt() + leg_r;
            let nut_inner_r = d.bolt_circle_mm * 0.5 - hex_nut_outer_radius_mm(d.bolt_dia_mm);
            assert!(
                leg_outer_r <= nut_inner_r - 21.9,
                "{std_name} DN{dn} {pn}: 把手支腿外缘 {leg_outer_r:.1} 超出螺母安全内缘 {:.1}",
                nut_inner_r - 22.0
            );
        }
        // 验证小口径高压法兰的筋板安全净距也严格避开六角螺母
        let r_clear = clear_radius_inside_bolt_circle(110.0, 14.0, 12.0);
        assert!(r_clear < 110.0 * 0.5 - hex_nut_outer_radius_mm(14.0) - 11.9);
    }
}
