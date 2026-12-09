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
    let is_handhole = std_u.contains("21529")
        || std_u.contains("21530")
        || std_u.contains("21531");
    let (dn_choices, rating_choices): (&'static [f64], &'static [&'static str]) =
        if std_u.contains("21515") {
            (&[400.0, 450.0, 500.0, 600.0], &["常压"])
        } else if std_u.contains("21516") || std_u.contains("21519") || std_u.contains("21522") {
            (&[400.0, 450.0, 500.0, 600.0], &["PN6"])
        } else if std_u.contains("21517") || std_u.contains("21520") || std_u.contains("21523") {
            (&[450.0, 500.0, 600.0], &["PN10", "PN16"])
        } else if std_u.contains("21518") || std_u.contains("21521") || std_u.contains("21524") {
            (&[450.0, 500.0, 600.0], &["PN16", "PN25", "PN40"])
        } else if std_u.contains("47021") {
            (&[450.0, 500.0, 600.0], &["PN2.5", "PN6", "PN10", "PN16"])
        } else if std_u.contains("21529") {
            (&[150.0, 250.0], &["PN6"])
        } else if std_u.contains("21530") {
            (&[150.0, 250.0], &["PN10", "PN16"])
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

    let dn_ok = if std_u.contains("21529") || std_u.contains("21530") || std_u.contains("21531") {
        crate::standards::data::parts_ext_data::handhole_combo_ok(standard, dn, rating)
    } else {
        spec.dn_choices.iter().any(|&c| (c - dn).abs() < 1.0)
    };
    if !dn_ok {
        return Err(invalid(
            "dn",
            format!("{standard} 标准表不覆盖 DN{dn:.0}；请核对标准与公称直径"),
        ));
    }

    let rating_ok = if std_u.contains("21515")
        || std_u.contains("21529")
        || std_u.contains("21530")
        || std_u.contains("21531")
    {
        true
    } else if std_u.contains("21518") {
        matches!(
            (dn.round() as i64, rat_u.as_str()),
            (450, "PN16")
                | (500, "PN16")
                | (600, "PN16")
                | (450, "PN25")
                | (500, "PN25")
                | (600, "PN25")
                | (450, "PN40")
                | (500, "PN40")
                | (600, "PN40")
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

pub const SIGHT_GLASS_DNS: &[f64] = &[50.0, 65.0, 80.0, 100.0, 125.0, 150.0, 200.0];

pub fn validate_sight_glass_dn(dn: f64) -> Result<(), PluginError> {
    if !SIGHT_GLASS_DNS.iter().any(|&d| (d - dn).abs() < 1.0) {
        return Err(invalid(
            "dn",
            format!(
                "NB/T 47017-2011 压力容器视镜仅覆盖 DN50/65/80/100/125/150/200，不支持 DN{dn:.0}"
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
            format!("NB/T 47065.3-2018 耳式支座仅支持 A1~A8 / B1~B8 / C1~C8，不支持 {m}"),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssot_manhole_validation_matches_spec() {
        assert!(validate_manhole_spec("HG/T 21515-2014", 500.0, "常压").is_ok());
        assert!(validate_manhole_spec("HG/T 21518-2014", 500.0, "PN16").is_ok());
        assert!(validate_manhole_spec("HG/T 21518-2014", 450.0, "PN40").is_ok());
        assert!(validate_manhole_spec("HG/T 21518-2014", 600.0, "PN25").is_ok());
        assert!(validate_manhole_spec("NB/T 47021-2012", 500.0, "PN10").is_ok());
        assert!(validate_manhole_spec("NB/T 47021-2012", 500.0, "PN40").is_err());
        assert!(validate_manhole_spec("HG/T 21529-2014", 150.0, "PN6").is_ok());
    }

    #[test]
    fn ssot_vessel_flange_and_sight_glass_validation() {
        assert_eq!(vessel_flange_pn_choices("NB/T 47021-2012"), &[0.25, 0.6, 1.0, 1.6]);
        assert!(validate_vessel_flange_pn("NB/T 47021-2012", 4.0).is_err());
        assert!(validate_vessel_flange_pn("NB/T 47023-2012", 4.0).is_ok());
        assert!(validate_sight_glass_dn(80.0).is_ok());
        assert!(validate_sight_glass_dn(65.0).is_ok());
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
                assert!(
                    r.hub_od_mm > dn && r.hub_od_mm < r.bolt_circle_mm,
                    "hub_od_mm out of (dn, bc): std={} ft={} rating={} dn={} hub={} bc={}",
                    r.std_code, r.ftype_code, r.rating_x10, r.dn_mm, r.hub_od_mm, r.bolt_circle_mm
                );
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
        ];
        for (std_name, dn, rating) in valid_combos {
            let hh = handhole_dims(std_name, dn, rating);
            let expected_hole = match hh.bolt_dia_mm.round() as u32 {
                16 => 18.0,
                20 => 22.0,
                24 => 26.0,
                27 => 30.0,
                30 => 33.0,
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
}
