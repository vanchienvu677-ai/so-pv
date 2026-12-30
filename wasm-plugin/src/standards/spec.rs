//! 统一标准规格约束与校验中心（Single Source of Truth）。
//!
//! 供 `dialog.rs`（动态表单下拉/提示）与各建造器（`manhole.rs` / `vessel_flange.rs` / `accessory.rs` / `vertical_support.rs`）共同调用，
//! 彻底消除"UI 放行但建造器报错"或"两处标准覆盖表不一致"的问题。

use crate::craft::plugin::types::PluginError;
use crate::error::invalid;

// ============================================================================
// 1. 人孔 / 手孔（HG/T 21515~21524-2014 / HG/T 21529~21531-2014 / NB/T 47021-2012）
// ============================================================================

#[derive(Debug, Clone, Copy)]
pub struct ManholeSpec {
    pub is_handhole: bool,
    pub dn_choices: &'static [f64],
    pub rating_choices: &'static [&'static str],
    pub default_dn: f64,
    #[allow(dead_code)]
    pub default_davit: bool,
}

pub fn manhole_spec(standard: &str) -> ManholeSpec {
    let std_u = standard.to_ascii_uppercase();
    let is_handhole = std_u.contains("21528")
        || std_u.contains("21529")
        || std_u.contains("21530")
        || std_u.contains("21531")
        || std_u.contains("21532")
        || std_u.contains("21533")
        || std_u.contains("21534")
        || std_u.contains("21535");
    let (dn_choices, rating_choices): (&'static [f64], &'static [&'static str]) =
        if std_u.contains("21515") {
            (&[400.0, 450.0, 500.0, 600.0], &["常压"])
        } else if std_u.contains("21525") {
            (&[400.0, 450.0, 500.0], &["常压"])
        } else if std_u.contains("21526") {
            (&[450.0], &["PN6"])
        } else if std_u.contains("21527") {
            (&[400.0, 450.0, 500.0], &["PN6"])
        } else if std_u.contains("21516") {
            (&[400.0, 450.0, 500.0, 600.0], &["PN6"])
        } else if std_u.contains("21519") || std_u.contains("21522") {
            (&[450.0, 500.0, 600.0], &["PN6"])
        } else if std_u.contains("21517") {
            (&[400.0, 450.0, 500.0, 600.0], &["PN10", "PN16"])
        } else if std_u.contains("21520") || std_u.contains("21523") {
            (&[450.0, 500.0, 600.0], &["PN10", "PN16"])
        } else if std_u.contains("21518") {
            (&[400.0, 450.0, 500.0, 600.0], &["PN16", "PN25", "PN40", "PN63"])
        } else if std_u.contains("21521") || std_u.contains("21524") {
            (&[450.0, 500.0, 600.0], &["PN16", "PN25", "PN40"])
        } else if std_u.contains("47021") {
            (&[450.0, 500.0, 600.0], &["PN2.5", "PN6", "PN10", "PN16"])
        } else if std_u.contains("21528") || std_u.contains("21533") {
            (&[150.0, 250.0], &["常压"])
        } else if std_u.contains("21534") {
            (&[150.0, 250.0], &["PN2.5"])
        } else if std_u.contains("21529") || std_u.contains("21535") {
            (&[150.0, 250.0], &["PN6"])
        } else if std_u.contains("21530") {
            (&[150.0, 250.0], &["PN10", "PN16"])
        } else if std_u.contains("21532") {
            (&[250.0], &["PN40", "PN63"])
        } else if std_u.contains("21531") {
            (&[150.0, 250.0], &["PN25", "PN40", "PN63"])
        } else {
            (
                &[150.0, 250.0, 400.0, 450.0, 500.0, 600.0],
                &["常压", "PN6", "PN10", "PN16", "PN25", "PN40", "PN63"],
            )
        };
    let preferred_dn = if is_handhole { 150.0 } else { 500.0 };
    let default_dn = if dn_choices.contains(&preferred_dn) {
        preferred_dn
    } else {
        dn_choices[0]
    };
    let default_davit = !is_handhole && !std_u.contains("21515");
    ManholeSpec {
        is_handhole,
        dn_choices,
        rating_choices,
        default_dn,
        default_davit,
    }
}

pub fn validate_manhole_spec(standard: &str, dn: f64, rating: &str) -> Result<(), PluginError> {
    let spec = manhole_spec(standard);
    let std_u = standard.to_ascii_uppercase();
    let rat_u = rating.to_ascii_uppercase().replace(' ', "");

    let dn_ok = if spec.is_handhole {
        crate::standards::data::parts_ext_data::handhole_combo_ok(standard, dn, rating)
    } else {
        spec.dn_choices.iter().any(|&c| (c - dn).abs() < 1.0)
    };
    if !dn_ok {
        return Err(invalid(
            "dn",
            format!("{standard} 标准表不覆盖 DN{dn:.0}（{rating}）；请核对标准、公称直径与压力等级"),
        ));
    }

    let rating_ok = if std_u.contains("21515") || std_u.contains("21525") {
        rat_u.is_empty() || rat_u == "常压" || rat_u == "PN0" || rat_u == "ATM"
    } else if spec.is_handhole {
        true
    } else if std_u.contains("21518") {
        matches!(
            (dn.round() as i64, rat_u.as_str()),
            (450, "PN16")
                | (500, "PN16")
                | (600, "PN16")
                | (400, "PN25")
                | (450, "PN25")
                | (500, "PN25")
                | (600, "PN25")
                | (400, "PN40")
                | (450, "PN40")
                | (500, "PN40")
                | (600, "PN40")
                | (400, "PN63")
        )
    } else {
        spec.rating_choices
            .iter()
            .any(|c| c.to_ascii_uppercase().replace(' ', "") == rat_u)
    };
    if !rating_ok {
        return Err(invalid(
            "pressure_rating",
            format!("{standard} 标准表不覆盖 {rating}；请核对压力等级"),
        ));
    }
    Ok(())
}

// ============================================================================
// 2. 容器设备法兰（NB/T 47021~47023-2012）
// ============================================================================

pub fn vessel_flange_pn_choices(standard: &str) -> &'static [f64] {
    if standard.contains("47021") {
        &[0.25, 0.6, 1.0, 1.6]
    } else if standard.contains("47022") {
        &[0.6, 1.0, 1.6, 2.5]
    } else {
        &[0.6, 1.0, 1.6, 2.5, 4.0, 6.4]
    }
}

pub fn validate_vessel_flange_pn(standard: &str, pn_mpa: f64) -> Result<(), PluginError> {
    let choices = vessel_flange_pn_choices(standard);
    if !choices.iter().any(|&p| (p - pn_mpa).abs() < 1e-6) {
        return Err(invalid(
            "pressure_mpa",
            format!(
                "{standard} 仅覆盖压力等级 {:?} MPa，不支持 {pn_mpa:.2} MPa",
                choices
            ),
        ));
    }
    Ok(())
}

// ============================================================================
// 3. 压力容器视镜（NB/T 47017-2011 表 4）
// ============================================================================

/// NB/T 47017-2011 表 1/表 4：规格仅 DN50/80/100/125/150/200，无 DN65。
pub const SIGHT_GLASS_DNS: &[f64] = &[50.0, 80.0, 100.0, 125.0, 150.0, 200.0];

pub fn validate_sight_glass_dn(dn: f64) -> Result<(), PluginError> {
    if !SIGHT_GLASS_DNS.iter().any(|&d| (d - dn).abs() < 1.0) {
        return Err(invalid(
            "dn",
            format!(
                "NB/T 47017-2011 压力容器视镜仅覆盖 DN50/80/100/125/150/200，不支持 DN{dn:.0}"
            ),
        ));
    }
    Ok(())
}

// ============================================================================
// 4. 立式容器支座型号校验（NB/T 47065.2/.3/.4-2018）
// ============================================================================

pub fn validate_ear_lug_model(model: &str) -> Result<(), PluginError> {
    let m = model.trim().to_ascii_uppercase();
    let ok = matches!(m.chars().next(), Some('A' | 'B' | 'C'))
        && m[1..].parse::<u32>().ok().is_some_and(|n| (1..=8).contains(&n));
    if !ok {
        return Err(invalid(
            "ear_model",
            format!("NB/T 47065.3-2018 表 1 仅 A1~A8 / B1~B8 / C1~C8（无 AN/BN/CN 型号；DN≤900 可按 8.3 不设垫板），不支持 {m}"),
        ));
    }
    Ok(())
}

pub fn validate_leg_support_spec(leg_type: &str, di_mm: f64) -> Result<(), PluginError> {
    let lt = leg_type.trim().to_ascii_uppercase();
    if !matches!(lt.as_str(), "A" | "AN" | "B" | "BN" | "C" | "CN") {
        return Err(invalid(
            "leg_type",
            format!("NB/T 47065.2-2018 腿式支座仅支持 A/AN/B/BN/C/CN，不支持 {lt}"),
        ));
    }
    let max_leg_di = if lt.starts_with('A') {
        1300.0
    } else if lt.starts_with('B') {
        1600.0
    } else {
        2000.0
    };
    if di_mm > max_leg_di {
        return Err(invalid(
            "leg_type",
            format!(
                "NB/T 47065.2-2018 {lt} 型支腿适用内径上限为 DN{max_leg_di:.0}，当前容器 DN{di_mm:.0} 建议改用裙座或刚性环支座"
            ),
        ));
    }
    Ok(())
}

pub fn validate_bracket_model(model: &str) -> Result<(), PluginError> {
    let m = model.trim().to_ascii_uppercase();
    let ok = match m.chars().next() {
        Some('A') => m.len() == 1 || m[1..].parse::<u32>().ok().is_some_and(|n| (1..=6).contains(&n)),
        Some('B') => m.len() == 1 || m[1..].parse::<u32>().ok().is_some_and(|n| (1..=8).contains(&n)),
        _ => false,
    };
    if !ok {
        return Err(invalid(
            "bracket_model",
            format!("NB/T 47065.4-2018 支承式支座仅支持 A/B 或 A1~A6/B1~B8，不支持 {m}"),
        ));
    }
    Ok(())
}

// ============================================================================
// 5. 刚性环支座（NB/T 47065.5-2018）与吊耳/耳轴（HG/T 21574-2018）边界校验
// ============================================================================

pub fn validate_rigid_ring_di(di_mm: f64) -> Result<(), PluginError> {
    if !di_mm.is_finite() || !(600.0..=8000.0).contains(&di_mm) {
        return Err(invalid(
            "dn",
            format!("NB/T 47065.5-2018 刚性环支座覆盖容器内径 DN600~DN8000，不支持 DN{di_mm:.0}"),
        ));
    }
    Ok(())
}

pub fn validate_lifting_lug_spec(style: &str, load_ton: f64) -> Result<(), PluginError> {
    let s = style.trim().to_ascii_uppercase();
    if !load_ton.is_finite() || load_ton < 0.5 {
        return Err(invalid("load_ton", "吊耳额定起重量需不小于 0.5 t"));
    }
    let max_ton = match s.as_str() {
        "TPB" | "TPA" | "HP" => 15.0,
        "AX" => 300.0,
        "SP" => 200.0,
        _ => {
            return Err(invalid(
                "lug_style",
                format!("HG/T 21574-2018 仅支持 SP / HP / TPB / TPA / AX 型吊耳，不支持 {s}"),
            ));
        }
    };
    if load_ton > max_ton {
        return Err(invalid(
            "load_ton",
            format!("HG/T 21574-2018 {s} 型吊耳标准表最大载荷上限为 {max_ton:.0} t（当前 {load_ton:.1} t）"),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssot_manhole_validation_matches_spec() {
        assert!(validate_manhole_spec("HG/T 21515-2014", 500.0, "常压").is_ok());
        assert!(validate_manhole_spec("HG/T 21515-2014", 500.0, "PN40").is_err());
        assert!(validate_manhole_spec("HG/T 21525-2014", 450.0, "PN16").is_err());
        assert!(validate_manhole_spec("HG/T 21517-2014", 400.0, "PN10").is_ok());
        assert!(validate_manhole_spec("HG/T 21517-2014", 400.0, "PN16").is_ok());
        assert!(validate_manhole_spec("HG/T 21518-2014", 400.0, "PN16").is_err());
        assert!(validate_manhole_spec("HG/T 21518-2014", 400.0, "PN25").is_ok());
        assert!(validate_manhole_spec("HG/T 21518-2014", 400.0, "PN63").is_ok());
        assert!(validate_manhole_spec("HG/T 21518-2014", 500.0, "PN63").is_err());
        assert!(validate_manhole_spec("HG/T 21518-2014", 500.0, "PN16").is_ok());
        assert!(validate_manhole_spec("HG/T 21518-2014", 450.0, "PN40").is_ok());
        assert!(validate_manhole_spec("HG/T 21518-2014", 600.0, "PN25").is_ok());
        assert!(validate_manhole_spec("HG/T 21519-2014", 400.0, "PN6").is_err());
        assert!(validate_manhole_spec("HG/T 21519-2014", 450.0, "PN6").is_ok());
        assert!(validate_manhole_spec("HG/T 21522-2014", 400.0, "PN6").is_err());
        assert!(validate_manhole_spec("HG/T 21522-2014", 450.0, "PN6").is_ok());
        assert!(validate_manhole_spec("NB/T 47021-2012", 500.0, "PN10").is_ok());
        assert!(validate_manhole_spec("NB/T 47021-2012", 500.0, "PN40").is_err());
        assert!(validate_manhole_spec("HG/T 21529-2014", 150.0, "PN6").is_ok());
        // 新增 8 项快开/常压人孔与手孔标准校验
        assert!(validate_manhole_spec("HG/T 21525-2014", 450.0, "常压").is_ok());
        assert!(validate_manhole_spec("HG/T 21525-2014", 600.0, "常压").is_err());
        assert!(validate_manhole_spec("HG/T 21526-2014", 450.0, "PN6").is_ok());
        assert!(validate_manhole_spec("HG/T 21526-2014", 500.0, "PN6").is_err());
        assert!(validate_manhole_spec("HG/T 21527-2014", 500.0, "PN6").is_ok());
        assert!(validate_manhole_spec("HG/T 21527-2014", 500.0, "PN16").is_err());
        assert!(validate_manhole_spec("HG/T 21528-2014", 150.0, "常压").is_ok());
        assert!(validate_manhole_spec("HG/T 21532-2014", 250.0, "PN40").is_ok());
        assert!(validate_manhole_spec("HG/T 21532-2014", 250.0, "PN63").is_ok());
        assert!(validate_manhole_spec("HG/T 21532-2014", 250.0, "PN25").is_err());
        assert!(validate_manhole_spec("HG/T 21532-2014", 150.0, "PN40").is_err());
        assert!(validate_manhole_spec("HG/T 21533-2014", 150.0, "常压").is_ok());
        assert!(validate_manhole_spec("HG/T 21534-2014", 250.0, "PN2.5").is_ok());
        assert!(validate_manhole_spec("HG/T 21534-2014", 250.0, "PN6").is_err());
        assert!(validate_manhole_spec("HG/T 21535-2014", 250.0, "PN6").is_ok());
    }

    #[test]
    fn ssot_vessel_flange_and_sight_glass_validation() {
        assert_eq!(vessel_flange_pn_choices("NB/T 47021-2012"), &[0.25, 0.6, 1.0, 1.6]);
        assert!(validate_vessel_flange_pn("NB/T 47021-2012", 4.0).is_err());
        assert!(validate_vessel_flange_pn("NB/T 47023-2012", 4.0).is_ok());
        assert!(validate_sight_glass_dn(80.0).is_ok());
        assert!(validate_sight_glass_dn(65.0).is_err());
        assert!(crate::standards::accessory::sight_glass_dims(65.0).is_none());
        assert!(validate_sight_glass_dn(40.0).is_err());
    }

    #[test]
    fn ssot_vertical_support_validation() {
        assert!(validate_ear_lug_model("B6").is_ok());
        assert!(validate_ear_lug_model("D1").is_err());
        assert!(validate_leg_support_spec("AN", 1300.0).is_ok());
        assert!(validate_leg_support_spec("AN", 1400.0).is_err());
        assert!(validate_leg_support_spec("BN", 1600.0).is_ok());
        assert!(validate_leg_support_spec("BN", 1800.0).is_err());
        assert!(validate_leg_support_spec("CN", 2000.0).is_ok());
        assert!(validate_leg_support_spec("CN", 2200.0).is_err());
        assert!(validate_bracket_model("A6").is_ok());
        assert!(validate_bracket_model("A7").is_err());
        assert!(validate_bracket_model("B8").is_ok());
        assert!(validate_bracket_model("C1").is_err());
    }

    #[test]
    fn invariant_vcad_flanges_geometry_and_monotonicity() {
        use crate::standards::data::vcad_flange_data::{STD_HG20623A, VCAD_FLANGES};
        use std::collections::BTreeMap;

        assert_eq!(VCAD_FLANGES.len(), 1866);
        let mut by_series: BTreeMap<(u8, u8, u16), Vec<(u16, f32)>> = BTreeMap::new();
        for r in VCAD_FLANGES {
            let dn = r.dn_mm as f32;
            assert!(
                r.od_mm > dn,
                "od_mm <= dn: std={} ft={} rating={} dn={} od={}",
                r.std_code, r.ftype_code, r.rating_x10, r.dn_mm, r.od_mm
            );
            assert!(
                r.bolt_circle_mm > dn && r.bolt_circle_mm < r.od_mm,
                "bolt_circle_mm out of (dn, od): std={} ft={} rating={} dn={} bc={} od={}",
                r.std_code, r.ftype_code, r.rating_x10, r.dn_mm, r.bolt_circle_mm, r.od_mm
            );
            if r.hub_od_mm > 0.0 {
                // HG/T 20592-2009 表 8.2.4-4 IF PN25 DN350 原表印 N=118（小于管外径，按标准原表保留）
                let is_20592_if_pn25_dn350 =
                    r.std_code == 0 && r.ftype_code == 3 && r.rating_x10 == 250 && r.dn_mm == 350;
                if is_20592_if_pn25_dn350 {
                    assert_eq!(r.hub_od_mm, 118.0);
                } else {
                    assert!(
                        r.hub_od_mm > dn && r.hub_od_mm < r.bolt_circle_mm,
                        "hub_od_mm out of (dn, bc): std={} ft={} rating={} dn={} hub={} bc={}",
                        r.std_code, r.ftype_code, r.rating_x10, r.dn_mm, r.hub_od_mm, r.bolt_circle_mm
                    );
                }
            }
            assert!(
                r.mass_kg < 20_000.0,
                "mass_kg abnormal: std={} ft={} rating={} dn={} mass={}",
                r.std_code, r.ftype_code, r.rating_x10, r.dn_mm, r.mass_kg
            );
            by_series
                .entry((r.std_code, r.ftype_code, r.rating_x10))
                .or_default()
                .push((r.dn_mm, r.bolt_circle_mm));
        }
        for ((std_code, ftype_code, rating_x10), mut rows) in by_series {
            rows.sort_by_key(|(dn, _)| *dn);
            for w in rows.windows(2) {
                let (dn0, bc0) = w[0];
                let (dn1, bc1) = w[1];
                // HG/T 20623A 在 DN900->DN950 处由 ASME B16.47 系列过渡，允许非单调
                if std_code == STD_HG20623A && dn0 == 900 && dn1 == 950 {
                    continue;
                }
                assert!(
                    bc1 >= bc0,
                    "bolt_circle_mm non-monotonic: std={} ft={} rating={} DN{}({}) -> DN{}({})",
                    std_code, ftype_code, rating_x10, dn0, bc0, dn1, bc1
                );
            }
        }
    }

    #[test]
    fn invariant_handhole_bolt_to_hole_mapping() {
        use crate::standards::data::parts_ext_data::handhole_dims;

        let valid_combos = [
            ("HG/T 21528-2014", 150.0, "常压"),
            ("HG/T 21528-2014", 250.0, "常压"),
            ("HG/T 21529-2014", 150.0, "PN6"),
            ("HG/T 21529-2014", 250.0, "PN6"),
            ("HG/T 21530-2014", 150.0, "PN10"),
            ("HG/T 21530-2014", 250.0, "PN10"),
            ("HG/T 21530-2014", 150.0, "PN16"),
            ("HG/T 21530-2014", 250.0, "PN16"),
            ("HG/T 21531-2014", 150.0, "PN25"),
            ("HG/T 21531-2014", 250.0, "PN25"),
            ("HG/T 21531-2014", 150.0, "PN40"),
            ("HG/T 21531-2014", 150.0, "PN63"),
            ("HG/T 21532-2014", 250.0, "PN40"),
            ("HG/T 21532-2014", 250.0, "PN63"),
            ("HG/T 21535-2014", 150.0, "PN6"),
            ("HG/T 21535-2014", 250.0, "PN6"),
        ];
        for (std_name, dn, rating) in valid_combos {
            let hh = handhole_dims(std_name, dn, rating);
            let expected_hole = match hh.bolt_dia_mm.round() as u32 {
                16 => 18.0,
                20 => 22.0,
                24 => 26.0,
                27 => 30.0,
                30 => 33.0,
                33 => 36.0,
                other => panic!("unexpected bolt_dia_mm M{} in {} DN{} {}", other, std_name, dn, rating),
            };
            assert_eq!(
                hh.bolt_hole_mm, expected_hole,
                "{} DN{} {}: M{} bolt must map to hole Φ{}, got Φ{}",
                std_name, dn, rating, hh.bolt_dia_mm, expected_hole, hh.bolt_hole_mm
            );
        }
    }

    #[test]
    fn invariant_saddle_four_bolt_l4_consistency() {
        use crate::standards::saddle::saddle_standard_dims;

        let dns = [
            2900.0, 3000.0, 3100.0, 3200.0, 3300.0, 3400.0, 3500.0, 3600.0, 3700.0, 3800.0,
            3900.0, 4000.0,
        ];
        for saddle_type in ["A", "B", "BII"] {
            for dn in dns {
                let d = saddle_standard_dims(dn, saddle_type);
                if d.bolt_x_pitch_mm > 0.0 {
                    let diff = (d.bolt_pitch_mm - 4.0 * d.bolt_x_pitch_mm).abs();
                    assert!(
                        diff <= 2.0,
                        "saddle {} DN{}: l2={} vs 4*l4={} (diff={})",
                        saddle_type,
                        dn,
                        d.bolt_pitch_mm,
                        4.0 * d.bolt_x_pitch_mm,
                        diff
                    );
                }
            }
        }
    }

    #[test]
    fn invariant_vessel_flange_stud_and_gasket_consistency() {
        use crate::standards::data::flange_ext_data::{
            nbt47024_gasket_for_std, nbt47027_stud, nbt47027_stud_for_flange,
        };
        use crate::standards::vessel_flange::vessel_flange_dims;

        // 1) NB/T 47022 PN1.6 仅覆盖 DN700~DN1400；DN1600+ 必须拒绝
        assert!(vessel_flange_dims("NB/T 47022-2012", 1.6, 1400.0).is_some());
        assert!(vessel_flange_dims("NB/T 47022-2012", 1.6, 1600.0).is_none());
        assert!(vessel_flange_dims("NB/T 47022-2012", 1.6, 2000.0).is_none());

        // 2) NB/T 47021 PN0.25 DN1100~1900 奇数整百补齐 & DN2000 OD=2130
        assert!(vessel_flange_dims("NB/T 47021-2012", 0.25, 1100.0).is_some());
        assert_eq!(
            vessel_flange_dims("NB/T 47021-2012", 0.25, 2000.0)
                .unwrap()
                .od_mm,
            2130.0
        );

        // 3) NB/T 47023 PN2.5 DN2600 总高 H=355 mm
        assert_eq!(
            vessel_flange_dims("NB/T 47023-2012", 2.5, 2600.0)
                .unwrap()
                .total_height_mm,
            355.0
        );

        // 4) 全量 NB/T 47021/47022/47023 法兰的螺柱与垫片尺寸自洽性
        let dns = [
            300.0, 350.0, 400.0, 450.0, 500.0, 550.0, 600.0, 650.0, 700.0, 800.0, 900.0, 1000.0,
            1100.0, 1200.0, 1300.0, 1400.0, 1500.0, 1600.0, 1700.0, 1800.0, 1900.0, 2000.0,
            2100.0, 2200.0, 2300.0, 2400.0, 2500.0, 2600.0,
        ];
        for std_name in ["NB/T 47021-2012", "NB/T 47022-2012", "NB/T 47023-2012"] {
            for &pn in vessel_flange_pn_choices(std_name) {
                for &dn in &dns {
                    let Some(vf) = vessel_flange_dims(std_name, pn, dn) else {
                        continue;
                    };
                    let gsk = nbt47024_gasket_for_std(std_name, pn, dn).unwrap_or_else(|| {
                        panic!("missing gasket for {std_name} PN{pn} DN{dn}")
                    });
                    assert!(
                        gsk.inner_d_mm >= dn && gsk.outer_d_mm <= vf.seal_od_mm + 1.0,
                        "gasket out of seal face for {std_name} PN{pn} DN{dn}: gsk=({}~{}) vs seal_od={}",
                        gsk.inner_d_mm, gsk.outer_d_mm, vf.seal_od_mm
                    );
                    let st = nbt47027_stud_for_flange(
                        pn,
                        dn,
                        vf.bolt_spec,
                        vf.bolt_count,
                        vf.thickness_mm,
                        gsk.thickness_mm,
                    )
                    .unwrap();
                    assert_eq!(st.bolt_spec, vf.bolt_spec);
                    assert_eq!(st.count, vf.bolt_count);
                    assert!(st.bolt_dia_mm < vf.bolt_hole_mm);
                    assert!(st.length_mm > 2.0 * vf.thickness_mm);

                    if std_name == "NB/T 47023-2012" {
                        let st_direct = nbt47027_stud(pn, dn).unwrap();
                        assert_eq!(st_direct.bolt_spec, vf.bolt_spec);
                        assert_eq!(st_direct.count, vf.bolt_count);
                    }
                }
            }
        }
    }

    #[test]
    fn invariant_ear_lug_tables_and_errata_bounds() {
        use crate::standards::data::fittings_safety_data::{
            find_breather_arrestor, find_rupture_disc, find_safety_valve,
        };
        use crate::standards::data::vcad_flange_data::{
            lookup as vcad_lookup, FTYPE_BL, FTYPE_IF, STD_HG20592, STD_HG20615, STD_HG20623A,
        };
        use crate::standards::pipe_flange::{flange_dims, flange_dims_by_type};
        use crate::standards::vertical_support::ear_lug_dims;

        // 1) NB/T 47065.3 耳式支座 24 档标准检验
        for lvl in 1..=8 {
            let a = ear_lug_dims(&format!("A{lvl}"));
            let b = ear_lug_dims(&format!("B{lvl}"));
            let c = ear_lug_dims(&format!("C{lvl}"));
            assert!(a.base_width_mm > a.base_depth_mm && a.base_depth_mm > a.bolt_radial_offset_mm);
            assert!(b.web_depth_mm > b.base_depth_mm);
            assert!(c.web_depth_mm > c.base_depth_mm);
            if lvl >= 6 {
                assert_eq!(a.cover_width_mm, 50.0);
                assert_eq!(b.cover_width_mm, 100.0);
            }
            if lvl <= 3 {
                assert_eq!(c.bolt_pitch_mm, 0.0);
            } else {
                assert!(c.bolt_pitch_mm >= 90.0);
            }
        }

        // 2) VcAD errata 固化及 Class 2500 一致性检验
        assert_eq!(vcad_lookup(STD_HG20615, FTYPE_BL, 25000, 15).unwrap().mass_kg, 3.18);
        assert_eq!(vcad_lookup(STD_HG20592, FTYPE_IF, 250, 350).unwrap().hub_od_mm, 118.0);
        assert_eq!(vcad_lookup(STD_HG20623A, FTYPE_BL, 6000, 1250).unwrap().mass_kg, 3494.4);
        let f2500 = flange_dims("HG/T 20615-2009", "Class 2500", 100.0, 114.3);
        let f2500_t = flange_dims_by_type("HG/T 20615-2009", "WN", "Class 2500", 100.0, 114.3);
        assert_eq!(f2500.hub_height_mm, f2500_t.hub_height_mm);
        assert_eq!(f2500.hub_od_mm, f2500_t.hub_od_mm);

        // 3) 安全附件及吊耳/刚性环超界严格拦截
        assert!(find_safety_valve(500, 16).is_none());
        assert!(find_rupture_disc(500, 16).is_none());
        assert!(find_breather_arrestor("ARRESTOR", 400).is_none());
        assert!(validate_lifting_lug_spec("AX", 350.0).is_err());
        assert!(validate_lifting_lug_spec("TPB", 20.0).is_err());
        assert!(validate_rigid_ring_di(9000.0).is_err());
    }

    #[test]
    fn invariant_standards_cross_table_integrity() {
        use crate::standards::accessory::lifting_lug_dims_for;
        use crate::standards::data::flange_ext_data::{
            hgt20611_kammprofile_gasket_for_pn, hgt20612_rtj_gasket, nbt47024_gasket_for_std,
            nbt47027_stud_for_flange,
        };
        use crate::standards::data::hx_data::find_gb151_tubesheet_hole_tolerance;
        use crate::standards::data::materials_data::MATERIALS;
        use crate::standards::data::process_rules_data::{gb150_pwht_rule, PwhtRule};
        use crate::standards::data::vcad_flange_data::{
            lookup as vcad_lookup, FTYPE_BL, FTYPE_WN, STD_HG20592, STD_HG20615, STD_HG20623A,
            VCAD_FLANGES,
        };
        use crate::standards::pipe_flange::{
            class_gasket_dims, class_stud_dims, pn_gasket_dims, rj_facing_dims,
        };
        use crate::standards::saddle::saddle_standard_dims;
        use crate::standards::vessel_flange::vessel_flange_dims;

        // 1) VcAD 全表：HG/T 20615/20623 Class>=600 rf_height_mm = 7.0（表 3.2.5-1 / 3.2.7-1/2），
        //    Class<=300 = 2.0；HG/T 20623A Class 600 DN1050 为 28 颗螺栓
        for r in VCAD_FLANGES {
            if matches!(r.std_code, 1..=3) {
                let expected_rf_h = if r.rating_x10 >= 6000 { 7.0 } else { 2.0 };
                assert!(
                    (r.rf_height_mm - expected_rf_h).abs() < 1e-4,
                    "Class rf_h mismatch: std={} ftype={} rat={} dn={} rf_h={} expected={}",
                    r.std_code,
                    r.ftype_code,
                    r.rating_x10,
                    r.dn_mm,
                    r.rf_height_mm,
                    expected_rf_h
                );
            }
            if r.bolt_count > 0 {
                assert_eq!(r.bolt_count % 4, 0, "bolt_count % 4 != 0: {r:?}");
            }
        }
        assert_eq!(
            vcad_lookup(STD_HG20623A, FTYPE_WN, 6000, 1050).unwrap().bolt_count,
            28
        );
        assert_eq!(
            vcad_lookup(STD_HG20623A, FTYPE_BL, 6000, 1050).unwrap().bolt_count,
            28
        );

        // 2) PN 缠绕垫（PN6~160）与齿形垫（PN10~160）全系列零螺栓孔干涉
        let pn_dns = [
            15.0, 20.0, 25.0, 32.0, 40.0, 50.0, 65.0, 80.0, 100.0, 125.0, 150.0, 200.0, 250.0,
            300.0, 350.0, 400.0, 450.0, 500.0, 600.0, 700.0, 800.0,
        ];
        for (pn_str, pn_num) in [
            ("PN6", 6),
            ("PN10", 10),
            ("PN16", 16),
            ("PN25", 25),
            ("PN40", 40),
            ("PN63", 63),
            ("PN100", 100),
            ("PN160", 160),
        ] {
            for &dn in &pn_dns {
                let Some(fl) = vcad_lookup(STD_HG20592, FTYPE_WN, pn_num * 10, dn as u16) else {
                    continue;
                };
                if let Some(g) = pn_gasket_dims(pn_str, dn) {
                    assert!(
                        g.d3_mm < g.d4_mm && g.d4_mm <= (fl.bolt_circle_mm - fl.bolt_hole_mm) as f64 + 0.5,
                        "PN gasket clash {pn_str} DN{dn}: d4={} vs K-L={}",
                        g.d4_mm,
                        fl.bolt_circle_mm - fl.bolt_hole_mm
                    );
                }
                if pn_num >= 10 {
                    if let Some(kp) = hgt20611_kammprofile_gasket_for_pn(dn, pn_num as u32) {
                        assert!(
                            kp.inner_d_mm < kp.outer_ring_od_mm
                                && kp.outer_ring_od_mm <= (fl.bolt_circle_mm - fl.bolt_hole_mm) as f64 + 0.5,
                            "kammprofile clash {pn_str} DN{dn}: od={} vs K-L={}",
                            kp.outer_ring_od_mm,
                            fl.bolt_circle_mm - fl.bolt_hole_mm
                        );
                    }
                }
            }
        }

        // 3) Class 缠绕垫（150~2500）与 RJ 环槽全系列同步且无螺栓杆干涉
        for (cls_str, cls_num) in [
            ("Class 150", 150u32),
            ("Class 300", 300),
            ("Class 600", 600),
            ("Class 900", 900),
            ("Class 1500", 1500),
            ("Class 2500", 2500),
        ] {
            for &dn in &pn_dns[..19] {
                if cls_num == 2500 && dn > 300.0 {
                    assert!(class_gasket_dims(cls_str, dn).is_none());
                    assert!(hgt20612_rtj_gasket(dn, cls_num).is_none());
                    continue;
                }
                let fl = vcad_lookup(STD_HG20615, FTYPE_WN, (cls_num * 10) as u16, dn as u16).unwrap();
                let st = class_stud_dims(cls_str, dn).unwrap();
                let g = class_gasket_dims(cls_str, dn).unwrap();
                assert!(
                    g.d3_mm < g.d4_mm && g.d4_mm <= fl.bolt_circle_mm as f64 - st.bolt_dia_mm + 0.5,
                    "Class gasket clash {cls_str} DN{dn}: d4={} vs K-bd={}",
                    g.d4_mm,
                    fl.bolt_circle_mm as f64 - st.bolt_dia_mm
                );
                if let Some(rtj) = hgt20612_rtj_gasket(dn, cls_num) {
                    let (d_min, _) = rj_facing_dims(cls_str, dn).unwrap();
                    assert!(d_min > rtj.pitch_dia_mm + rtj.width_a_mm);
                }
            }
        }

        // 4) 容器法兰密封面/垫片/螺柱修复校验
        // NB/T 47023-2012 表 1 PN1.0 DN1900：D3=1978、D4=1973（原表 D3-D4=5，非常规 3）
        let vf_1900 = vessel_flange_dims("NB/T 47023-2012", 1.0, 1900.0).unwrap();
        assert_eq!((vf_1900.seal_id_mm, vf_1900.tongue_od_mm), (1978.0, 1973.0));
        // PN2.5 DN2200：按 NB/T 47023-2012 表 1 原表取 78
        let vf_2200 = vessel_flange_dims("NB/T 47023-2012", 2.5, 2200.0).unwrap();
        assert_eq!(vf_2200.bolt_count, 78);
        assert_eq!(
            crate::standards::vessel_flange::BOLT_COUNT_NOTE_47023_PN25_DN2200,
            "按 NB/T 47023-2012 表 1 取 78"
        );
        let vf_47022_1400 = vessel_flange_dims("NB/T 47022-2012", 1.6, 1400.0).unwrap();
        assert_eq!(vf_47022_1400.seal_od_mm - vf_47022_1400.seal_id_mm, 20.0);
        let g_06_2400 = nbt47024_gasket_for_std("NB/T 47023-2012", 0.6, 2400.0).unwrap();
        assert_eq!(g_06_2400.standard, "NB/T 47024-2012");
        assert!(nbt47024_gasket_for_std("NB/T 47023-2012", 1.0, 2800.0).is_some());
        assert!(nbt47024_gasket_for_std("NB/T 47023-2012", 1.6, 3000.0).is_some());
        for spec in ["M56", "M60", "M64", "M68"] {
            assert!(nbt47027_stud_for_flange(4.0, 2000.0, spec, 40, 150.0, 4.5).is_some());
        }

        // 5) HG/T 21574 吊耳孔心距与总高、标准几何不变量、PWHT 52 牌号、鞍座 DN168、管孔公差 16 档
        for style in ["TPB", "HP", "SP"] {
            for &t in &[1.0, 3.5, 7.5, 10.0, 15.0, 50.0, 150.0] {
                let d = lifting_lug_dims_for(style, t);
                assert!(
                    (d.hole_center_mm + d.width_mm * 0.5 - d.height_mm).abs() < 1e-6,
                    "{style} {t}t: hole_center={} + w/2={} != height={}",
                    d.hole_center_mm,
                    d.width_mm * 0.5,
                    d.height_mm
                );
                assert!(d.hole_center_mm > d.hole_dia_mm * 0.5 + 10.0);
                if style == "SP" {
                    assert!(d.width_mm >= d.ring_od_mm && d.ring_od_mm > d.hole_dia_mm);
                    assert!((d.bottom_width_mm - d.width_mm).abs() < 1e-6);
                    assert!(d.pad_height_mm > d.width_mm);
                    assert!(d.slot_height_mm < d.pad_width_mm);
                    assert!(d.ring_thk_mm > 0.0 && d.ring_thk_mm <= d.pad_thk_mm);
                } else {
                    assert!(d.bottom_width_mm > d.width_mm);
                    assert!((d.taper_angle_deg - 20.0).abs() < 1e-6);
                }
            }
        }
        for m in MATERIALS {
            // 06Ni9DR/9NI 不在 GB/T 150.4-2024 表 4 中，8.4.6 仅豁免铬镍奥氏体/双相不锈钢，须人工核定
            if m.grade.contains("06NI9DR") || m.grade == "9NI" {
                assert_eq!(gb150_pwht_rule(m.grade), PwhtRule::Unknown);
                continue;
            }
            assert_ne!(
                gb150_pwht_rule(m.grade),
                PwhtRule::Unknown,
                "PWHT rule missing for material {}",
                m.grade
            );
        }
        let s168 = saddle_standard_dims(168.0, "BI");
        assert!(s168.rib_bottom_width_mm <= s168.wear_width_mm);
        for &od in &[10.0, 12.0, 14.0, 16.0, 19.0, 20.0, 22.0, 25.0, 30.0, 32.0, 35.0, 38.0, 45.0, 50.0, 55.0, 57.0] {
            assert!(find_gb151_tubesheet_hole_tolerance(od, "I", 1200.0).is_some());
            assert!(find_gb151_tubesheet_hole_tolerance(od, "II", 1200.0).is_some());
        }
    }

    /// SOLI-4 对照修复回归：P0-1/P0-3/P0-4/P0-5/P1-1/P1-2。
    #[test]
    fn soli4_standard_data_fixes_regression() {
        use crate::standards::data::parts_ext_data::handhole_dims;
        use crate::standards::data::vcad_flange_data::{
            lookup as vcad_lookup, FTYPE_BL, FTYPE_SO, FTYPE_WN, STD_HG20592, STD_HG20615,
            STD_HG20623A, STD_HG20623B,
        };
        use crate::standards::saddle::saddle_standard_dims;
        use crate::standards::vessel_flange::vessel_flange_dims;

        // P0-1：HG/T 20615 / 20623A / 20623B Class>=600 突面高度 7.0；Class300 仍为 2.0
        assert_eq!(vcad_lookup(STD_HG20615, FTYPE_WN, 15000, 100).unwrap().rf_height_mm, 7.0);
        assert_eq!(vcad_lookup(STD_HG20615, FTYPE_SO, 6000, 100).unwrap().rf_height_mm, 7.0);
        assert_eq!(vcad_lookup(STD_HG20615, FTYPE_BL, 6000, 100).unwrap().rf_height_mm, 7.0);
        assert_eq!(vcad_lookup(STD_HG20615, FTYPE_WN, 3000, 100).unwrap().rf_height_mm, 2.0);
        assert_eq!(vcad_lookup(STD_HG20623A, FTYPE_WN, 6000, 1000).unwrap().rf_height_mm, 7.0);
        assert_eq!(vcad_lookup(STD_HG20623A, FTYPE_BL, 6000, 1000).unwrap().rf_height_mm, 7.0);
        assert_eq!(vcad_lookup(STD_HG20623B, FTYPE_WN, 6000, 650).unwrap().rf_height_mm, 7.0);
        assert_eq!(vcad_lookup(STD_HG20623B, FTYPE_BL, 6000, 650).unwrap().rf_height_mm, 7.0);

        // P0-3：HG/T 20592 SO50 PN10/PN16 hub_h=10；SO250 PN6 C=22、hub_h=22
        let so50_10 = vcad_lookup(STD_HG20592, FTYPE_SO, 100, 50).unwrap();
        assert_eq!((so50_10.thickness_mm, so50_10.hub_height_mm), (18.0, 10.0));
        let so50_16 = vcad_lookup(STD_HG20592, FTYPE_SO, 160, 50).unwrap();
        assert_eq!((so50_16.thickness_mm, so50_16.hub_height_mm), (18.0, 10.0));
        let so250_6 = vcad_lookup(STD_HG20592, FTYPE_SO, 60, 250).unwrap();
        assert_eq!((so250_6.thickness_mm, so250_6.hub_height_mm), (22.0, 22.0));

        // P0-4：HG/T 21532-2014 表 2.0.3 RF 型 b（法兰厚）/b1（盖厚）
        let hh63 = handhole_dims("HG/T 21532-2014", 250.0, "PN63");
        assert_eq!((hh63.flange_thk_mm, hh63.cover_thk_mm), (46.0, 44.0));
        let hh40 = handhole_dims("HG/T 21532-2014", 250.0, "PN40");
        assert_eq!((hh40.flange_thk_mm, hh40.cover_thk_mm), (38.0, 36.0));

        // P0-5：NB/T 47065.1-2018 表 5/6/7 小直径鞍座 l3/b3
        for (dn, l3, b3) in [
            (168.0, 0.0, 96.0),
            (219.0, 0.0, 96.0),
            (273.0, 0.0, 96.0),
            (300.0, 0.0, 116.0),
            (325.0, 0.0, 116.0),
            (350.0, 0.0, 116.0),
            (356.0, 0.0, 116.0),
            (400.0, 0.0, 116.0),
            (406.0, 0.0, 116.0),
            (450.0, 0.0, 116.0),
            (500.0, 250.0, 150.0),
            (550.0, 280.0, 150.0),
            (600.0, 300.0, 150.0),
            (650.0, 330.0, 150.0),
            (700.0, 350.0, 150.0),
            (750.0, 380.0, 150.0),
            (800.0, 400.0, 170.0),
            (850.0, 430.0, 170.0),
            (900.0, 450.0, 170.0),
            (950.0, 470.0, 170.0),
        ] {
            let d = saddle_standard_dims(dn, "BI");
            assert_eq!(
                (d.rib_len_mm, d.rib_bottom_width_mm),
                (l3, b3),
                "saddle DN{dn}"
            );
        }

        // P1-1：NB/T 47023-2012 表 1 PN1.0 DN1900 D4=1973
        let vf_1900 = vessel_flange_dims("NB/T 47023-2012", 1.0, 1900.0).unwrap();
        assert_eq!(vf_1900.tongue_od_mm, 1973.0);
        // PN2.5 DN2200 螺栓数按 NB/T 47023-2012 表 1 取 78
        let vf_2200 = vessel_flange_dims("NB/T 47023-2012", 2.5, 2200.0).unwrap();
        assert_eq!(vf_2200.bolt_count, 78);
    }

    /// SOLI-3 P0/P1 标准数据修复回归。
    #[test]
    fn soli3_p0_p1_standard_data_regression() {
        use crate::standards::accessory::{lifting_lug_dims_for, lifting_lug_dims_for_series};
        use crate::standards::data::flange_ext_data::hgt20592_hp_flange;
        use crate::standards::data::hx_data::{
            find_gb151_tie_rod, find_gb151_tubesheet_hole_tolerance, gb151_baffle_min_thickness_mm,
        };
        use crate::standards::data::materials_data::{lookup_lining, lookup_material};
        use crate::standards::data::parts_ext_data::{
            handhole_dims, recommended_straight_flange_mm, ring_support_dims,
        };
        use crate::standards::data::process_rules_data::{
            gb150_pwht_required_with_context, PwhtContext,
        };
        use crate::standards::data::vcad_flange_data::{
            lookup as vcad_lookup, FTYPE_LFSE, STD_HG20615,
        };
        use crate::standards::data::vcad_platform_data::{gb4053_rail_height_mm, SEI_CAGE};
        use crate::standards::data::vcad_saddle_data::lookup_saddle_load;
        use crate::standards::saddle::saddle_standard_dims;

        // P0-1 PWHT：09MnNiDR 温度分段、应力腐蚀、极度危害、预热 100℃ 门槛
        assert_eq!(
            gb150_pwht_required_with_context(
                "09MnNiDR",
                20.0,
                PwhtContext { design_temp_c: Some(-50.0), ..Default::default() }
            ),
            Some(true)
        );
        assert_eq!(
            gb150_pwht_required_with_context(
                "09MnNiDR",
                20.0,
                PwhtContext { design_temp_c: Some(0.0), ..Default::default() }
            ),
            Some(false)
        );
        assert_eq!(
            gb150_pwht_required_with_context(
                "Q345R",
                10.0,
                PwhtContext { stress_corrosion: true, ..Default::default() }
            ),
            Some(true)
        );
        assert_eq!(
            gb150_pwht_required_with_context(
                "Q235B",
                10.0,
                PwhtContext { extreme_hazard: true, ..Default::default() }
            ),
            Some(true)
        );
        assert_eq!(
            gb150_pwht_required_with_context(
                "Q345R",
                35.0,
                PwhtContext { preheated_100c: true, ..Default::default() }
            ),
            Some(false)
        );
        assert_eq!(
            gb150_pwht_required_with_context("Q345R", 35.0, PwhtContext::default()),
            Some(true)
        );

        // P0-7 鞍座：小直径筋板数 1/2、大口径 BII 表、BIII/BIV/BV 不误映射 BII
        assert_eq!(saddle_standard_dims(168.0, "BI").rib_count, 1);
        assert_eq!(saddle_standard_dims(450.0, "BI").rib_count, 1);
        assert_eq!(saddle_standard_dims(500.0, "BI").rib_count, 2);
        assert_eq!(saddle_standard_dims(950.0, "BIII").rib_count, 2);
        assert_eq!(saddle_standard_dims(4100.0, "BII").clearance_h_mm, 250.0);
        assert_eq!(saddle_standard_dims(6000.0, "BII").saddle_width_mm, 520.0);
        assert!(lookup_saddle_load("BIII", 500.0).is_none());
        assert!(lookup_saddle_load("BIV", 500.0).is_none());
        assert!(lookup_saddle_load("BV", 500.0).is_none());
        assert_eq!(lookup_saddle_load("BII", 1000.0).unwrap().model_key, "BII-1000-150");

        // P0-8 刚性环：全 38 档
        let rr_a = ring_support_dims("A", 4200.0);
        assert_eq!((rr_a.ring_width_mm, rr_a.mass_kg), (275.0, 3093.0));
        let rr_b = ring_support_dims("B", 4200.0);
        assert_eq!((rr_b.ring_width_mm, rr_b.mass_kg), (370.0, 4565.0));
        assert_eq!(ring_support_dims("A", 8000.0).ring_width_mm, 450.0);

        // P1-1/P1-2 材料标准号
        assert_eq!(lookup_material("Q420R").unwrap().standard, "GB/T 713.2-2023");
        assert_eq!(lookup_material("Q420R").unwrap().category, "低合金容器钢");
        assert_eq!(lookup_lining("BRICK").unwrap().standard, "HG/T 20676-1990");

        // P1-5 HG/T 20592 PN100/PN160 高压 WN
        assert_eq!(hgt20592_hp_flange(100, 10.0), Some((100.0, 20.0, 70.0, 14.0, 4, 2.0)));
        assert_eq!(hgt20592_hp_flange(100, 400.0), None);
        assert_eq!(hgt20592_hp_flange(160, 10.0), Some((100.0, 20.0, 70.0, 14.0, 4, 2.0)));
        assert_eq!(hgt20592_hp_flange(160, 20.0).unwrap().1, 24.0);
        assert_eq!(hgt20592_hp_flange(160, 32.0).unwrap().1, 28.0);
        assert_eq!(hgt20592_hp_flange(160, 40.0).unwrap().1, 28.0);

        // P1-7 GB/T 151-2026 表 7-29/7-42/7-43/7-31
        assert_eq!(gb151_baffle_min_thickness_mm(4000.0, 1000.0), Some(24.0));
        assert_eq!(gb151_baffle_min_thickness_mm(5000.0, 1300.0), Some(26.0));
        assert_eq!(gb151_baffle_min_thickness_mm(5500.0, 1600.0), Some(28.0));
        assert_eq!(find_gb151_tie_rod(25.0, 5500.0).unwrap().min_count, 74);
        assert_eq!(find_gb151_tie_rod(19.0, 1200.0).unwrap().thread_depth_la_mm, 16.0);
        assert_eq!(find_gb151_tie_rod(25.0, 1200.0).unwrap().thread_depth_la_mm, 22.0);
        assert_eq!(
            find_gb151_tubesheet_hole_tolerance(25.0, "II", 900.0)
                .unwrap()
                .baffle_hole_dia_mm,
            25.70
        );

        // P1-8 GB/T 25198-2023 直边高度仅 25/40
        assert_eq!(recommended_straight_flange_mm("EHA", 1200.0, 30.0), 25.0);
        assert_eq!(recommended_straight_flange_mm("EHA", 2400.0, 46.0), 40.0);

        // P1-9 TPB-7 与显式系列选择
        assert_eq!(lifting_lug_dims_for("TPB", 15.0).thickness_mm, 42.0);
        let tpb7 = lifting_lug_dims_for_series("TPB", 15.0, Some(7));
        assert_eq!((tpb7.thickness_mm, tpb7.pad_width_mm), (44.0, 560.0));

        // P1-10 GB 4053-2025 笼箍 50×6 与 <2m 护栏 900
        assert_eq!((SEI_CAGE.hoop_height_mm, SEI_CAGE.hoop_thick_mm), (50.0, 6.0));
        assert_eq!(gb4053_rail_height_mm(1500.0), 900.0);
        assert_eq!(gb4053_rail_height_mm(2000.0), 1050.0);
        assert_eq!(gb4053_rail_height_mm(25000.0), 1200.0);

        // P1-4 手孔 21532 b/b1 与 21528 DN150 螺栓孔
        let hh32 = handhole_dims("HG/T 21532-2014", 250.0, "PN40");
        assert_eq!((hh32.flange_thk_mm, hh32.cover_thk_mm), (38.0, 36.0));
        let hh28 = handhole_dims("HG/T 21528-2014", 150.0, "常压");
        assert_eq!(hh28.bolt_hole_mm, 18.0);

        // P1-15/P1-6：20615 LFSE DN200 K=298.58；20592 WN PN16 DN1600 L=56
        assert_eq!(
            vcad_lookup(STD_HG20615, FTYPE_LFSE, 1500, 200)
                .unwrap()
                .bolt_circle_mm,
            298.58
        );
    }

    /// SOLI-6 全字段重比回归：修正 SOLI-4 对照脚本字段映射后确认的 so-pv 数据错误。
    #[test]
    fn soli6_standard_data_fixes_regression() {
        use crate::standards::data::parts_ext_data::handhole_dims;
        use crate::standards::data::vcad_flange_data::{
            lookup as vcad_lookup, FTYPE_BL, FTYPE_IF, FTYPE_WN, STD_HG20592, STD_HG20623A,
        };

        // 1) HG/T 20592-2009 表 8.2.9-1 BL PN2.5 法兰盖厚度 C（DN32~DN1000，原误用 PN6 值）
        for (dn, thk) in [
            (32u16, 16.0),
            (40, 16.0),
            (50, 16.0),
            (65, 16.0),
            (80, 18.0),
            (100, 18.0),
            (125, 20.0),
            (150, 20.0),
            (200, 22.0),
            (250, 24.0),
            (300, 24.0),
            (350, 26.0),
            (400, 28.0),
            (450, 30.0),
            (500, 30.0),
            (600, 32.0),
            (700, 36.0),
            (800, 38.0),
            (900, 40.0),
            (1000, 42.0),
        ] {
            let r = vcad_lookup(STD_HG20592, FTYPE_BL, 25, dn).unwrap();
            assert_eq!(r.thickness_mm, thk, "BL PN2.5 DN{dn}");
        }

        // 2) HG/T 20592-2009 表 8.2.3-2 / 8.2.4-3 WN/IF PN16 DN1600/1800 螺栓孔直径 L=56
        for dn in [1600u16, 1800] {
            assert_eq!(vcad_lookup(STD_HG20592, FTYPE_WN, 160, dn).unwrap().bolt_hole_mm, 56.0);
            assert_eq!(vcad_lookup(STD_HG20592, FTYPE_IF, 160, dn).unwrap().bolt_hole_mm, 56.0);
        }

        // 3) HG/T 20592-2009 表 8.2.4-1 IF PN6 DN600 法兰厚度 C=30
        assert_eq!(vcad_lookup(STD_HG20592, FTYPE_IF, 60, 600).unwrap().thickness_mm, 30.0);

        // 4) HG/T 20592-2009 表 3.2.5-1 IF PN25 DN700~DN1200 密封面 d
        for (dn, d) in [(700u16, 820.0), (800, 930.0), (900, 1030.0), (1000, 1140.0), (1200, 1350.0)] {
            assert_eq!(vcad_lookup(STD_HG20592, FTYPE_IF, 250, dn).unwrap().rf_od_mm, d, "IF PN25 DN{dn}");
        }

        // 5) HG/T 20623A-2009 表 7.0.1-2 / 7.0.1-3 WN/BL 螺栓数 28
        for dn in [1150u16, 1350, 1400] {
            assert_eq!(vcad_lookup(STD_HG20623A, FTYPE_WN, 3000, dn).unwrap().bolt_count, 28);
            assert_eq!(vcad_lookup(STD_HG20623A, FTYPE_BL, 3000, dn).unwrap().bolt_count, 28);
        }
        assert_eq!(vcad_lookup(STD_HG20623A, FTYPE_WN, 6000, 1250).unwrap().bolt_count, 28);
        assert_eq!(vcad_lookup(STD_HG20623A, FTYPE_BL, 6000, 1250).unwrap().bolt_count, 28);

        // 6) HG/T 21528 / 21535 表 2.0.3 盖厚 b1（非凸台 b2）
        let hh28_150 = handhole_dims("HG/T 21528-2014", 150.0, "常压");
        assert_eq!((hh28_150.flange_thk_mm, hh28_150.cover_thk_mm), (10.0, 6.0));
        let hh28_250 = handhole_dims("HG/T 21528-2014", 250.0, "常压");
        assert_eq!((hh28_250.flange_thk_mm, hh28_250.cover_thk_mm), (12.0, 8.0));
        let hh35_150 = handhole_dims("HG/T 21535-2014", 150.0, "PN6");
        assert_eq!((hh35_150.flange_thk_mm, hh35_150.cover_thk_mm), (18.0, 18.0));
        let hh35_250 = handhole_dims("HG/T 21535-2014", 250.0, "PN6");
        assert_eq!((hh35_250.flange_thk_mm, hh35_250.cover_thk_mm), (22.0, 24.0));
    }
}
