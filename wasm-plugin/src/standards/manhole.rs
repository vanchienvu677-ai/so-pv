//! 人孔与手孔标准（HG/T 21515~21524-2014 / HG/T 21529~21531-2014 / NB/T 47021-2012）。

use super::pipe_flange::{facing_dims, flange_dims};
use super::vessel_flange::vessel_flange_dims;
pub use crate::standards::data::parts_ext_data::handhole_dims;

/// HG/T 21516~21524-2014 / NB/T 47021-2012 标准人孔 1:1 精确尺寸表（含回转盖与吊盖附属件参数）。
#[derive(Debug, Clone, Copy)]
pub struct ManholeDims {
    pub pipe_od_mm: f64,
    pub flange_od_mm: f64,
    pub flange_thk_mm: f64,
    pub cover_thk_mm: f64,
    pub bolt_circle_mm: f64,
    pub bolt_hole_mm: f64,
    pub bolt_count: u32,
    pub bolt_dia_mm: f64,
    pub bolt_len_mm: f64,
    pub hinge_a_mm: f64,
    pub handle_b_mm: f64,
    #[allow(dead_code)]
    pub hinge_span_l_mm: f64,
    pub hinge_pin_d_mm: f64,
    /// true = 垂直/水平吊盖人孔（HG/T 21521 / 21523），false = 回转盖人孔（HG/T 21516 / 21518）
    pub is_davit_hang: bool,
    /// 吊盖人孔吊柱总高 H3（21521）或吊臂高度 H2（21523）；回转盖为 0
    pub davit_h3_mm: f64,
}

pub fn manhole_dims(standard: &str, dn: f64, rating: &str) -> ManholeDims {
    let orig_u = standard.to_ascii_uppercase();
    let mut std_u = orig_u.clone();
    let mut rat_u = rating.to_ascii_uppercase();

    // HG/T 21529~21531-2014 钢制手孔（DN150 / DN250）
    if orig_u.contains("21529")
        || orig_u.contains("21530")
        || orig_u.contains("21531")
        || dn <= 260.0
    {
        let hh = crate::standards::data::parts_ext_data::handhole_dims(standard, dn, rating);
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
            hinge_a_mm: hh.flange_od_mm * 0.65,
            handle_b_mm: 100.0,
            hinge_span_l_mm: 120.0,
            hinge_pin_d_mm: 16.0,
            is_davit_hang: false,
            davit_h3_mm: 0.0,
        };
    }

    // HG/T 21515-2014 常压人孔（全平面 FF，M16 轻型法兰与盖）
    if orig_u.contains("21515") {
        let (od, fd, ft, ct, bc, bh, bn, bd, bl, ha, hb, hl, hd) = if dn >= 580.0 {
            (
                630.0, 755.0, 18.0, 12.0, 705.0, 18.0, 16, 16.0, 75.0, 410.0, 225.0, 300.0, 20.0,
            )
        } else if dn >= 480.0 {
            (
                530.0, 645.0, 18.0, 12.0, 600.0, 18.0, 16, 16.0, 75.0, 355.0, 175.0, 250.0, 20.0,
            )
        } else if dn >= 430.0 {
            (
                480.0, 595.0, 16.0, 10.0, 550.0, 18.0, 12, 16.0, 70.0, 330.0, 150.0, 200.0, 20.0,
            )
        } else {
            (
                426.0, 540.0, 16.0, 10.0, 495.0, 18.0, 12, 16.0, 70.0, 300.0, 125.0, 200.0, 20.0,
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
            let bolt_dia = if vf.bolt_hole_mm <= 19.0 { 16.0 } else { 20.0 };
            let cover_thk = (vf.thickness_mm - 4.0).max(22.0);
            let bolt_len = ((vf.thickness_mm + cover_thk + 2.0 * bolt_dia + 25.0) / 5.0).ceil() * 5.0;
            return ManholeDims {
                pipe_od_mm: dn_key + 16.0,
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
            };
        }
    }

    // 同族标准共用主体法兰表，铰链/吊柱参数在各自返回前按原标准独立区分：
    // 21519/21522→21516（PL PN6），21517/21520→21523（SO PN10/16），21524→21521（WN PN16/25/40）。
    if orig_u.contains("21519") || orig_u.contains("21522") {
        std_u = "HG/T 21516-2014".into();
        rat_u = "PN6".into();
    } else if orig_u.contains("21517") || orig_u.contains("21520") {
        std_u = "HG/T 21523-2014".into();
    } else if orig_u.contains("21524") {
        std_u = "HG/T 21521-2014".into();
    }

    // HG/T 21521-2014 垂直吊盖带颈对焊法兰人孔（表 2.0.3 PN16/PN25/PN40）
    if std_u.contains("21521") {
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
        let (handle_b_mm, hinge_span_l_mm, davit_h3_mm) = if orig_u.contains("21524") {
            // HG/T 21524-2014 水平吊盖带颈对焊法兰人孔：无把手，短铰链跨距 130，水平吊柱高 H2。
            let h2 = if rat_u.contains("40") {
                if dn >= 580.0 { 240.0 } else if dn >= 480.0 { 228.0 } else { 224.0 }
            } else if rat_u.contains("25") || rat_u.contains("300") {
                if dn >= 580.0 { 230.0 } else if dn >= 480.0 { 220.0 } else { 216.0 }
            } else if dn >= 580.0 {
                224.0
            } else if dn >= 480.0 {
                214.0
            } else {
                210.0
            };
            (0.0, 130.0, h2)
        } else {
            (hb, 200.0, h3)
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
            handle_b_mm,
            hinge_span_l_mm,
            hinge_pin_d_mm: d0,
            is_davit_hang: true,
            davit_h3_mm,
        };
    }

    // HG/T 21523-2014 水平吊盖带颈平焊法兰人孔（表 2.0.3 PN10/PN16）
    if std_u.contains("21523") {
        let (od, fd, ft, ct, bc, bh, bn, bd, bl, ha, h2, d0) =
            if rat_u.contains("PN10") || rat_u.contains("1.0") {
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
        let (handle_b_mm, hinge_span_l_mm, hinge_pin_d_mm, is_davit_hang, davit_h3_mm) = if orig_u.contains("21517") {
            // HG/T 21517-2014 回转盖带颈平焊法兰人孔：非吊盖，采用回转铰链与把手。
            let hb = if dn >= 580.0 { 250.0 } else if dn >= 480.0 { 200.0 } else { 175.0 };
            let hl = if dn >= 580.0 { 350.0 } else if dn >= 480.0 { 300.0 } else { 250.0 };
            (hb, hl, 24.0, false, 0.0)
        } else if orig_u.contains("21520") {
            // HG/T 21520-2014 垂直吊盖带颈平焊法兰人孔：垂直吊柱高 H3，吊盖跨距 200。
            let hb = if dn >= 580.0 { 400.0 } else { 300.0 };
            let h3 = if dn >= 580.0 { 590.0 } else if dn >= 480.0 { 528.0 } else { 490.0 };
            (hb, 200.0, d0, true, h3)
        } else {
            (0.0, 130.0, d0, true, h2)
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
            handle_b_mm,
            hinge_span_l_mm,
            hinge_pin_d_mm,
            is_davit_hang,
            davit_h3_mm,
        };
    }

    let is_pn6 = rat_u.contains("PN6") || rat_u.contains("0.6");
    let is_pn40 = rat_u.contains("40");
    let is_pn25 = rat_u.contains("25") || rat_u.contains("300");

    // 1:1 原件表：HG/T 21516-2014（PN6）& HG/T 21518-2014（PN16/PN25/PN40）表 2.0.3
    let (od, fd, ft, ct, bc, bh, bn, bd, bl, ha, hb, hl, hd) = if is_pn6 {
        // HG/T 21516-2014 表 2.0.3 PN6
        if dn >= 580.0 {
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
        }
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
        } else {
            (
                480.0, 685.0, 57.0, 55.0, 610.0, 39.0, 20, 36.0, 205.0, 390.0, 175.0, 250.0, 30.0,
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
        } else {
            (
                480.0, 670.0, 46.0, 44.0, 600.0, 36.0, 20, 33.0, 180.0, 375.0, 175.0, 250.0, 24.0,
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

    let (handle_b_mm, hinge_span_l_mm, hinge_pin_d_mm, is_davit_hang, davit_h3_mm) = if orig_u.contains("21519") {
        // HG/T 21519-2014 垂直吊盖板式平焊法兰人孔（PN6）
        let hb_v = if dn >= 580.0 { 400.0 } else { 300.0 };
        let h3_v = if dn >= 580.0 { 550.0 } else if dn >= 480.0 { 510.0 } else if dn >= 430.0 { 480.0 } else { 460.0 };
        (hb_v, 200.0, 36.0, true, h3_v)
    } else if orig_u.contains("21522") {
        // HG/T 21522-2014 水平吊盖板式平焊法兰人孔（PN6）
        let h2_v = if dn >= 580.0 { 215.0 } else if dn >= 480.0 { 205.0 } else if dn >= 430.0 { 200.0 } else { 195.0 };
        (0.0, 130.0, 36.0, true, h2_v)
    } else {
        (hb, hl, hd, false, 0.0)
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
        handle_b_mm,
        hinge_span_l_mm,
        hinge_pin_d_mm,
        is_davit_hang,
        davit_h3_mm,
    }
}

/// HG/T 21518-2014 / HG/T 21521-2014 人孔筒节标准壁厚 s 与人孔高度 H1、H2（mm）。
///
/// 只返回标准表明确覆盖的 (DN, PN) 组合；其它标准或规格返回 None，
/// 由调用方回退到既有参数，避免把非标准值伪装成标准值。
pub fn manhole_std_neck(standard: &str, dn: f64, rating: &str) -> Option<(f64, f64, f64)> {
    let orig_u = standard.to_ascii_uppercase();
    if orig_u.contains("21515") {
        // HG/T 21515-2014 常压人孔：独立筒节壁厚与高度（不受压力等级影响）。
        let row = match dn.round() as i64 {
            400 => (6.0, 200.0, 75.0),
            450 => (6.0, 200.0, 75.0),
            500 => (6.0, 210.0, 80.0),
            600 => (6.0, 220.0, 85.0),
            _ => return None,
        };
        return Some(row);
    }
    let mut std_u = orig_u.clone();
    let mut rat_u = rating.to_ascii_uppercase().replace(' ', "");
    if orig_u.contains("21519") || orig_u.contains("21522") {
        std_u = "HG/T 21516-2014".into();
        rat_u = "PN6".into();
    } else if orig_u.contains("21517") || orig_u.contains("21520") {
        std_u = "HG/T 21523-2014".into();
    } else if orig_u.contains("21524") {
        std_u = "HG/T 21521-2014".into();
    }
    let is_21529 = std_u.contains("21529");
    let is_21530 = std_u.contains("21530");
    let is_21531 = std_u.contains("21531");
    let is_21516 = std_u.contains("21516");
    let is_21523 = std_u.contains("21523");
    if is_21516 {
        // HG/T 21516-2014 回转盖板式平焊法兰人孔（PN6，表 2.0.3）。
        let row = match dn.round() as i64 {
            400 => (6.0, 210.0, 102.0),
            450 => (6.0, 220.0, 104.0),
            500 => (6.0, 230.0, 104.0),
            600 => (6.0, 240.0, 110.0),
            _ => return None,
        };
        if rat_u != "PN6" {
            return None;
        }
        return Some(row);
    }
    if is_21523 {
        // HG/T 21523-2014 水平吊盖带颈平焊法兰人孔（PN10/PN16，表 2.0.3）。
        let pn10 = rat_u.contains("10");
        let pn16 = rat_u.contains("16");
        let row = match (dn.round() as i64, pn10, pn16) {
            (450, true, false) => (8.0, 290.0, 198.0),
            (500, true, false) => (8.0, 300.0, 198.0),
            (600, true, false) => (8.0, 320.0, 204.0),
            (450, false, true) => (10.0, 300.0, 210.0),
            (500, false, true) => (10.0, 320.0, 214.0),
            (600, false, true) => (10.0, 340.0, 224.0),
            _ => return None,
        };
        return Some(row);
    }
    if is_21529 || is_21530 || is_21531 {
        // HG/T 21529/21530/21531-2014 手孔表只覆盖 DN150 / DN250。
        if !crate::standards::data::parts_ext_data::handhole_combo_ok(standard, dn, rating) {
            return None;
        }
        let hh = crate::standards::data::parts_ext_data::handhole_dims(standard, dn, rating);
        return Some((hh.pipe_wall_mm, hh.h1_mm, hh.h2_mm));
    }
    let is_21518 = std_u.contains("21518");
    let is_21521 = std_u.contains("21521");
    if !is_21518 && !is_21521 {
        return None;
    }
    let pn40 = rat_u.contains("40");
    let pn25 = rat_u.contains("25") || rat_u.contains("300");
    // HG/T 21518-2014 与 HG/T 21521-2014 均覆盖 DN450/500/600 × PN16/25/40 全部 9 组规格。
    let row = match (dn.round() as i64, pn40, pn25) {
        (450, false, false) => (10.0, 240.0, 120.0),
        (500, false, false) => (12.0, 260.0, 124.0),
        (600, false, false) => (12.0, 280.0, 134.0),
        (450, false, true) => (12.0, 250.0, 126.0),
        (500, false, true) => (12.0, 280.0, 128.0),
        (600, false, true) => (12.0, 290.0, 138.0),
        (450, true, false) => (14.0, 270.0, 137.0),
        (500, true, false) => (14.0, 290.0, 137.0),
        (600, true, false) => (16.0, 310.0, 152.0),
        _ => return None,
    };
    Some(row)
}

/// 带颈对焊人孔/手孔的标准锥颈（轮毂）外径与高度（mm）。
/// 采用 HG/T 20592-2009 对应压力等级/DN 的 WN 法兰颈部表；
/// 板式平焊、带颈平焊与甲型平焊人孔没有锥颈，返回 None。
pub fn manhole_hub_dims(
    standard: &str,
    dn: f64,
    rating: &str,
    pipe_od_mm: f64,
) -> Option<(f64, f64)> {
    let std_u = standard.to_ascii_uppercase();
    let is_wn = std_u.contains("21518")
        || std_u.contains("21521")
        || std_u.contains("21524")
        || std_u.contains("21531");
    if !is_wn {
        return None;
    }
    let fd = flange_dims("HG/T 20592-2009", rating, dn, pipe_od_mm);
    if fd.hub_height_mm > 2.0 && fd.hub_od_mm > pipe_od_mm + 0.5 {
        Some((fd.hub_od_mm, fd.hub_height_mm))
    } else {
        None
    }
}

/// 人孔/手孔 RF 突面直径与突面高度（mm）。标准人孔均为 RF 密封面。
pub fn manhole_rf_dims(standard: &str, dn: f64, rating: &str) -> Option<(f64, f64)> {
    let std_u = standard.to_ascii_uppercase();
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
        || std_u.contains("21531");
    if std_u.contains("21515") {
        // 常压人孔为 FF 全平面密封，无突面。
        return None;
    }
    if !is_manhole {
        return None;
    }
    facing_dims(rating, dn).map(|(d, _, _)| (d, 2.0))
}

