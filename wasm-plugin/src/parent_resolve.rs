//! 附属件父主构件解析与封头外表面定位公共层。
//!
//! 统一收拢各附属件模块（管口、人孔、补强圈、加强圈、鞍座、立式支座、容器法兰、
//! 盘管、内件、通用附件）的父件查找、ID/OD 折算内径、串联槽位定位、轴向基准校验
//! 与 4 类封头（椭圆 / 球形 / 碟形 / 平盖）外表面精确求点，避免多处复制粘贴造成
//! 校验口径漂移或遗漏新封头类型。

use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::schema::Document;
use crate::topology::{self, Slot};

#[derive(Debug, Clone)]
pub struct ResolvedParent {
    #[allow(dead_code)]
    pub id: String,
    pub kind: String,
    pub component: String,
    pub body: Option<String>,
    pub slot: Slot,
    pub di_mm: f64,
    pub thickness_mm: f64,
    pub direction: String,
    pub material: String,
    pub cone_large_di_mm: f64,
    pub cone_small_di_mm: f64,
    pub crown_radius_mm: Option<f64>,
    pub knuckle_radius_mm: Option<f64>,
    pub straight_flange_mm: Option<f64>,
}

/// 查找父主构件并统一解析串联槽位、折算内径与壁厚。
pub fn resolve_parent(
    doc: &Document,
    parent_id: &str,
    allowed_kinds: &[&str],
    kind_err_msg: &str,
) -> Result<(ResolvedParent, Vec<Slot>), PluginError> {
    let assembly = doc.assembly().cloned().unwrap_or_default();
    let slots = topology::layout(&assembly.main_components).map_err(|e| invalid("assembly", e))?;
    let comp = assembly
        .main_components
        .iter()
        .find(|c| c.id == parent_id)
        .ok_or_else(|| invalid("parent_id", format!("找不到父主构件 {parent_id}")))?;
    if !allowed_kinds.contains(&comp.kind.as_str()) {
        return Err(invalid("parent_id", kind_err_msg));
    }
    let slot = slots
        .iter()
        .find(|s| s.id == comp.id)
        .cloned()
        .ok_or_else(|| invalid("parent_id", "父件缺少串联槽位"))?;
    let d = comp
        .params
        .get("diameter_mm")
        .and_then(|v| v.as_f64())
        .ok_or_else(|| invalid("parent_id", "父件缺少直径参数"))?;
    let t = comp
        .params
        .get("nominal_thickness_mm")
        .or_else(|| comp.params.get("thickness_mm"))
        .and_then(|v| v.as_f64())
        .ok_or_else(|| invalid("parent_id", "父件缺少壁厚参数"))?;
    let basis = comp
        .params
        .get("diameter_basis")
        .and_then(|v| v.as_str())
        .unwrap_or("ID");
    let di = if basis.eq_ignore_ascii_case("OD") {
        d - 2.0 * t
    } else {
        d
    };
    let to_di = |raw_d: f64| {
        if basis.eq_ignore_ascii_case("OD") {
            raw_d - 2.0 * t
        } else {
            raw_d
        }
    };
    let cone_l = comp
        .params
        .get("large_diameter_mm")
        .and_then(|v| v.as_f64())
        .map(to_di)
        .unwrap_or(di);
    let cone_s = comp
        .params
        .get("small_diameter_mm")
        .and_then(|v| v.as_f64())
        .map(to_di)
        .unwrap_or(di);

    let resolved = ResolvedParent {
        id: comp.id.clone(),
        kind: comp.kind.clone(),
        component: comp.component.clone(),
        body: comp
            .params
            .get("body")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        slot,
        di_mm: di,
        thickness_mm: t,
        direction: comp
            .params
            .get("direction")
            .and_then(|v| v.as_str())
            .unwrap_or("+X")
            .to_string(),
        material: comp
            .params
            .get("material")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Q345R")
            .to_string(),
        cone_large_di_mm: cone_l,
        cone_small_di_mm: cone_s,
        crown_radius_mm: comp.params.get("crown_radius_mm").and_then(|v| v.as_f64()),
        knuckle_radius_mm: comp
            .params
            .get("knuckle_radius_mm")
            .and_then(|v| v.as_f64()),
        straight_flange_mm: comp
            .params
            .get("straight_flange_mm")
            .and_then(|v| v.as_f64()),
    };
    Ok((resolved, slots))
}

/// 统一校验轴向基准与位置，并返回世界 X 坐标。
pub fn resolve_axial_x(
    slot: &Slot,
    axial_ref: &str,
    axial_pos_mm: f64,
    parent_label: &str,
) -> Result<f64, PluginError> {
    if axial_ref != "left_tl" && axial_ref != "right_tl" {
        return Err(invalid("axial_ref", "轴向基准只能是 left_tl 或 right_tl"));
    }
    if !axial_pos_mm.is_finite() || axial_pos_mm < 0.0 || axial_pos_mm > slot.length_mm {
        return Err(invalid(
            "axial_pos_mm",
            format!(
                "轴向位置需在{parent_label} 0 ~ {:.1} mm 范围内",
                slot.length_mm
            ),
        ));
    }
    Ok(if axial_ref == "right_tl" {
        slot.end_mm() - axial_pos_mm
    } else {
        slot.start_mm + axial_pos_mm
    })
}

/// 计算 4 类封头（平盖 / 半球 / 碟形 / 2:1 椭圆）在偏心距 `offset_mm` 处的外表面世界 X 坐标。
///
/// 数学口径与 `geometry.rs` 中各封头的回转轮廓严格一致：
/// - `flat_head`：朝 +X 取 `slot.end_mm()`，朝 -X 取 `slot.start_mm`；
/// - `spherical_head`：球冠外半径 `R = Di/2 + t`，直边 `h2`；
/// - `dished_head`：球冠段（圆心 `xc_s = h2 + hi - Ri`，外半径 `Ri + t`）与过渡环壳段
///   （圆心 `(h2, Di/2 - r_k)`，外半径 `r_k + t`）分段精确求值；
/// - `elliptical_head`：2:1 椭圆外半轴 `a = Di/2 + t`、`b = Di/4 + t`，直边 `h2`。
pub fn head_outer_surface_x(parent: &ResolvedParent, offset_mm: f64) -> f64 {
    let sign = if parent.direction.eq_ignore_ascii_case("-X") {
        -1.0
    } else {
        1.0
    };
    let tangent_x = if sign < 0.0 {
        parent.slot.end_mm()
    } else {
        parent.slot.start_mm
    };
    let di = parent.di_mm;
    let t = parent.thickness_mm;

    match parent.kind.as_str() {
        "flat_head" => {
            if sign < 0.0 {
                parent.slot.start_mm
            } else {
                parent.slot.end_mm()
            }
        }
        "spherical_head" => {
            let r_s = di / 2.0 + t;
            let h2 = parent
                .straight_flange_mm
                .unwrap_or_else(|| (parent.slot.length_mm - di / 2.0).max(0.0));
            let sph_x = (r_s * r_s - offset_mm * offset_mm).max(0.0).sqrt();
            tangent_x + sign * (h2 + sph_x)
        }
        "dished_head" => {
            let ri = parent.crown_radius_mm.unwrap_or(di);
            let r_k = parent.knuckle_radius_mm.unwrap_or(0.10 * di);
            let denom = ri - r_k;
            let cos_t = if denom.abs() > 1e-6 {
                ((di / 2.0 - r_k) / denom).clamp(-1.0, 1.0)
            } else {
                0.0
            };
            let theta = cos_t.acos();
            let hi = ri - (ri - r_k) * theta.sin();
            let h2 = parent
                .straight_flange_mm
                .unwrap_or_else(|| (parent.slot.length_mm - hi).max(0.0));
            let ro_s = ri + t;
            let y_join = ro_s * cos_t;
            let dx = if offset_mm <= y_join {
                let xc_s = h2 + hi - ri;
                xc_s + (ro_s * ro_s - offset_mm * offset_mm).max(0.0).sqrt()
            } else {
                let yc_k = di / 2.0 - r_k;
                let ro_k = r_k + t;
                let dy = (offset_mm - yc_k).max(0.0);
                h2 + (ro_k * ro_k - dy * dy).max(0.0).sqrt()
            };
            tangent_x + sign * dx
        }
        _ => {
            let a = (di / 2.0 + t).max(1e-6);
            let b = di / 4.0 + t;
            let h2 = parent
                .straight_flange_mm
                .unwrap_or_else(|| (parent.slot.length_mm - di / 4.0).max(0.0));
            let ell_x = b * (1.0 - (offset_mm / a).powi(2)).max(0.0).sqrt();
            tangent_x + sign * (h2 + ell_x)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_head(
        kind: &str,
        dir: &str,
        start: f64,
        len: f64,
        di: f64,
        t: f64,
        h2: f64,
    ) -> ResolvedParent {
        ResolvedParent {
            id: "head_1".into(),
            kind: kind.into(),
            component: "HEAD_1".into(),
            body: Some("BODY".into()),
            slot: Slot {
                id: "head_1".into(),
                start_mm: start,
                length_mm: len,
            },
            di_mm: di,
            thickness_mm: t,
            direction: dir.into(),
            material: "Q345R".into(),
            cone_large_di_mm: di,
            cone_small_di_mm: di,
            crown_radius_mm: if kind == "dished_head" {
                Some(di)
            } else {
                None
            },
            knuckle_radius_mm: if kind == "dished_head" {
                Some(0.10 * di)
            } else {
                None
            },
            straight_flange_mm: Some(h2),
        }
    }

    #[test]
    fn dished_head_apex_matches_exact_profile_not_elliptical() {
        // DN2400, t=14, Ri=2400, r=240, h2=40
        // cos_t = (1200-240)/(2400-240) = 960/2160 = 4/9
        // hi = 2400 - 2160 * sin(acos(4/9)) ≈ 464.5579
        let di = 2400.0_f64;
        let t = 14.0_f64;
        let h2 = 40.0_f64;
        let cos_t: f64 = (1200.0 - 240.0) / (2400.0 - 240.0);
        let hi = di - (di - 240.0) * cos_t.acos().sin();
        let p = make_head("dished_head", "+X", 4000.0, hi + h2, di, t, h2);
        let x0 = head_outer_surface_x(&p, 0.0);
        assert!((x0 - (4000.0 + h2 + hi + t)).abs() < 1e-6);
        // 与椭圆封头顶点 (4000 + 40 + 600 + 14 = 4654) 的差值 = 600 - hi ≈ 134.942 mm
        assert!(((4654.0 - x0) - (600.0 - hi)).abs() < 0.05);
    }

    #[test]
    fn dished_head_knuckle_and_negative_direction() {
        let di = 2400.0_f64;
        let t = 14.0_f64;
        let h2 = 40.0_f64;
        let cos_t: f64 = (1200.0 - 240.0) / (2400.0 - 240.0);
        let hi = di - (di - 240.0) * cos_t.acos().sin();
        let p_left = make_head("dished_head", "-X", -(hi + h2), hi + h2, di, t, h2);
        // 顶点在 -(h2 + hi + t)
        assert!((head_outer_surface_x(&p_left, 0.0) + (h2 + hi + t)).abs() < 1e-6);
        // 外边缘（offset = di/2 + t）落在直边终点 -h2
        assert!((head_outer_surface_x(&p_left, di / 2.0 + t) + h2).abs() < 1e-6);
    }

    #[test]
    fn resolve_axial_x_validates_ref_and_bounds() {
        let slot = Slot {
            id: "shell_1".into(),
            start_mm: 100.0,
            length_mm: 4000.0,
        };
        assert_eq!(
            resolve_axial_x(&slot, "left_tl", 500.0, "父筒节").unwrap(),
            600.0
        );
        assert_eq!(
            resolve_axial_x(&slot, "right_tl", 500.0, "父筒节").unwrap(),
            3600.0
        );
        assert!(resolve_axial_x(&slot, "center", 500.0, "父筒节").is_err());
        assert!(resolve_axial_x(&slot, "left_tl", 4001.0, "父筒节").is_err());
    }
}
