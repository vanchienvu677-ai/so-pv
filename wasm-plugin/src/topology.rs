//! 串联拓扑：主构件沿装配点主轴首尾相接，附属件按父件 + 轴向基准定位。
//!
//! 这一层是纯函数，不碰宿主命令，便于在 `cargo test` 里用真实数字回归。
//! 坐标一律为世界 X（卧式主轴），单向递增；立式走 `elevation_mm` 分支，见 `vertical_z`。

use crate::schema::{Attachment, MainComponent};
use serde_json::{Map, Value};

#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    pub id: String,
    pub start_mm: f64,
    pub length_mm: f64,
}

impl Slot {
    pub fn end_mm(&self) -> f64 {
        self.start_mm + self.length_mm
    }
}

fn num(params: &Map<String, Value>, key: &str) -> Option<f64> {
    params.get(key).and_then(|v| v.as_f64())
}

/// 单个主构件沿主轴的占用长度。
///
/// EHA 2:1 椭圆封头总深度 = Di/4 + 直边 h2（GB/T 25198）。
/// 未知类型返回 None，由调用方决定是报错还是跳过——不猜。
pub fn axial_length_mm(kind: &str, params: &Map<String, Value>) -> Option<f64> {
    match kind {
        "shell" | "cone" => num(params, "length_mm"),
        "elliptical_head" => {
            let d = num(params, "diameter_mm")?;
            let h2 = num(params, "straight_flange_mm").unwrap_or(40.0);
            let basis = params
                .get("diameter_basis")
                .and_then(|v| v.as_str())
                .unwrap_or("ID");
            let di = if basis.eq_ignore_ascii_case("OD") {
                d - 2.0 * num(params, "nominal_thickness_mm").unwrap_or(0.0)
            } else {
                d
            };
            Some(di / 4.0 + h2)
        }
        "flat_head" => num(params, "total_depth_mm")
            .or_else(|| num(params, "thickness_mm"))
            .or(Some(0.0)),
        "dished_head" => {
            if let Some(td) = num(params, "total_depth_mm") {
                return Some(td);
            }
            let d = num(params, "diameter_mm")?;
            let h2 = num(params, "straight_flange_mm").unwrap_or(25.0);
            let basis = params
                .get("diameter_basis")
                .and_then(|v| v.as_str())
                .unwrap_or("ID");
            let di = if basis.eq_ignore_ascii_case("OD") {
                d - 2.0 * num(params, "nominal_thickness_mm").unwrap_or(0.0)
            } else {
                d
            };
            let ri = num(params, "crown_radius_mm").unwrap_or(di);
            let r_k = num(params, "knuckle_radius_mm").unwrap_or(0.10 * di);
            let hi = if (ri - r_k).abs() > 1e-6 {
                let cos_t = ((di / 2.0 - r_k) / (ri - r_k)).clamp(-1.0, 1.0);
                ri - (ri - r_k) * cos_t.acos().sin()
            } else {
                ri
            };
            Some(hi + h2)
        }
        // 半球形封头（EHS）：总深 = 半径 R + 直边 h2。
        "spherical_head" => {
            let d = num(params, "diameter_mm")?;
            let h2 = num(params, "straight_flange_mm").unwrap_or(25.0);
            let basis = params
                .get("diameter_basis")
                .and_then(|v| v.as_str())
                .unwrap_or("ID");
            let di = if basis.eq_ignore_ascii_case("OD") {
                d - 2.0 * num(params, "nominal_thickness_mm").unwrap_or(0.0)
            } else {
                d
            };
            Some(di / 2.0 + h2)
        }
        _ => None,
    }
}

/// 按数组顺序首尾串联；返回每个主构件的起点与长度。
/// 任一构件长度无法确定时返回 Err(构件 id)，避免带着错误坐标继续重排。
pub fn layout(components: &[MainComponent]) -> Result<Vec<Slot>, String> {
    let mut out = Vec::with_capacity(components.len());
    let mut cursor = 0.0_f64;
    for c in components {
        let len = axial_length_mm(&c.kind, &c.params)
            .ok_or_else(|| format!("主构件 {} 缺少可计算轴向长度（type={}）", c.id, c.kind))?;
        let dir = c
            .params
            .get("direction")
            .and_then(|v| v.as_str())
            .unwrap_or("+X");
        // 朝 -X 的构件（左封头）从串联点往回长，不推进游标；
        // 这样「左封头 [-H,0] → 筒节 [0,L] → 右封头 [L,L+H]」是一条连续轴。
        if dir.eq_ignore_ascii_case("-X") {
            out.push(Slot {
                id: c.id.clone(),
                start_mm: cursor - len,
                length_mm: len,
            });
        } else {
            out.push(Slot {
                id: c.id.clone(),
                start_mm: cursor,
                length_mm: len,
            });
            cursor += len;
        }
    }
    Ok(out)
}

/// 附属件相对父件的轴向位置 → 世界 X。
/// `axial_ref`：left_tl（父件左切线）/ right_tl（父件右切线）/ assembly_left。
pub fn attachment_x(a: &Attachment, slots: &[Slot]) -> Option<f64> {
    let pos = num(&a.params, "axial_pos_mm")?;
    let parent = a.parent_id.as_deref()?;
    let slot = slots.iter().find(|s| s.id == parent)?;
    let reference = a
        .params
        .get("axial_ref")
        .and_then(|v| v.as_str())
        .unwrap_or("left_tl");
    Some(match reference {
        "right_tl" => slot.end_mm() - pos,
        _ => slot.start_mm + pos,
    })
}

/// 立式（orientation = vertical）：附属件目标世界 Z = 装配点 origin_z + elevation_mm。
/// 标高体系（v1.6 §4.2）：elevation_datum 必为 vessel_base（底部基准 = 装配点原点），
/// elevation_mm 自底部基准量到管口中心线；不依赖父件槽位，槽位仅用于归属判定。
pub fn attachment_z(a: &Attachment, origin_z: f64) -> Option<f64> {
    let datum = a
        .params
        .get("elevation_datum")
        .and_then(|v| v.as_str())
        .unwrap_or("vessel_base");
    if datum != "vessel_base" {
        return None;
    }
    let el = num(&a.params, "elevation_mm")?;
    Some(origin_z + el)
}

/// 按装配朝向给出附属件目标坐标：卧式取 X，立式取 Z。
/// 立式缺 elevation_datum/elevation_mm 时返回 None（由调用方跳过并报告）。
pub fn attachment_target(
    orientation: &str,
    a: &Attachment,
    slots: &[Slot],
    origin: &[f64; 3],
) -> Option<f64> {
    if orientation.eq_ignore_ascii_case("vertical") {
        attachment_z(a, origin[2]).or_else(|| attachment_x(a, slots))
    } else {
        attachment_x(a, slots)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn comp(id: &str, kind: &str, params: Value) -> MainComponent {
        MainComponent {
            id: id.into(),
            kind: kind.into(),
            component: format!("C_{id}"),
            params: params.as_object().cloned().unwrap_or_default(),
            extra: Map::new(),
        }
    }

    fn shell_params(len: f64) -> Value {
        json!({ "diameter_basis": "ID", "diameter_mm": 2400, "nominal_thickness_mm": 14, "length_mm": len })
    }

    #[test]
    fn shells_are_joined_end_to_end() {
        let comps = vec![
            comp("shell_1", "shell", shell_params(4000.0)),
            comp("shell_2", "shell", shell_params(1000.0)),
        ];
        let slots = layout(&comps).unwrap();
        assert_eq!(slots[0].start_mm, 0.0);
        assert_eq!(slots[0].length_mm, 4000.0);
        assert_eq!(slots[1].start_mm, 4000.0);
        assert_eq!(slots[1].end_mm(), 5000.0);
    }

    #[test]
    fn eha_depth_is_quarter_diameter_plus_straight_flange() {
        let p = json!({ "diameter_basis": "ID", "diameter_mm": 2400, "straight_flange_mm": 40 });
        // 2400/4 + 40 = 640
        assert_eq!(
            axial_length_mm("elliptical_head", p.as_object().unwrap()),
            Some(640.0)
        );
    }

    #[test]
    fn od_basis_head_uses_inner_diameter() {
        let p = json!({ "diameter_basis": "OD", "diameter_mm": 2428, "nominal_thickness_mm": 14, "straight_flange_mm": 40 });
        assert_eq!(
            axial_length_mm("elliptical_head", p.as_object().unwrap()),
            Some(640.0)
        );
    }

    #[test]
    fn head_plus_shell_layout() {
        let comps = vec![
            comp(
                "head_left",
                "elliptical_head",
                json!({ "diameter_basis": "ID", "diameter_mm": 2400, "straight_flange_mm": 40 }),
            ),
            comp("shell_1", "shell", shell_params(4000.0)),
        ];
        let slots = layout(&comps).unwrap();
        assert_eq!(slots[0].length_mm, 640.0);
        assert_eq!(slots[1].start_mm, 640.0);
    }

    #[test]
    fn attachment_uses_left_tangent_by_default() {
        let comps = vec![comp("shell_1", "shell", shell_params(4000.0))];
        let slots = layout(&comps).unwrap();
        let a = Attachment {
            id: "nozzle_n1".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("shell_1".into()),
            component: None,
            params: json!({ "axial_pos_mm": 1200.0, "axial_ref": "left_tl" })
                .as_object()
                .cloned()
                .unwrap(),
            extra: Map::new(),
        };
        assert_eq!(attachment_x(&a, &slots), Some(1200.0));
    }

    #[test]
    fn left_head_grows_backwards_and_shell_starts_at_tangent() {
        let comps = vec![
            comp(
                "head_left",
                "elliptical_head",
                json!({ "diameter_basis": "ID", "diameter_mm": 2400, "straight_flange_mm": 40, "direction": "-X" }),
            ),
            comp("shell_1", "shell", shell_params(4000.0)),
        ];
        let slots = layout(&comps).unwrap();
        assert_eq!(slots[0].start_mm, -640.0);
        assert_eq!(slots[0].end_mm(), 0.0);
        assert_eq!(slots[1].start_mm, 0.0);
        assert_eq!(slots[1].end_mm(), 4000.0);
    }

    #[test]
    fn unknown_component_type_is_an_error_not_a_guess() {
        let comps = vec![comp("x", "mystery", json!({}))];
        assert!(layout(&comps).is_err());
    }
}

#[cfg(test)]
mod vertical_tests {
    use super::*;
    use serde_json::json;

    fn att(params: Value) -> Attachment {
        Attachment {
            id: "nozzle_n2".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("shell_1".into()),
            component: None,
            params: params.as_object().cloned().unwrap(),
            extra: Map::new(),
        }
    }

    /// v1.6 §4.2 立式示例：elevation_datum=vessel_base，标高量到管口中心线。
    #[test]
    fn vertical_nozzle_uses_elevation_from_base() {
        let a = att(json!({ "elevation_datum": "vessel_base", "elevation_mm": 2800.0 }));
        let origin = [0.0, 0.0, 100.0];
        assert_eq!(
            attachment_target("vertical", &a, &[], &origin),
            Some(2900.0)
        );
    }

    #[test]
    fn vertical_without_elevation_is_none_not_guess() {
        let a = att(json!({ "axial_pos_mm": 1200.0 }));
        assert_eq!(attachment_target("vertical", &a, &[], &[0.0; 3]), None);
    }

    #[test]
    fn horizontal_still_uses_axial_path() {
        let a = att(json!({ "axial_pos_mm": 1200.0, "axial_ref": "left_tl" }));
        let comps = vec![MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "C_shell_1".into(),
            params: json!({ "length_mm": 4000.0 }).as_object().cloned().unwrap(),
            extra: Map::new(),
        }];
        let slots = layout(&comps).unwrap();
        assert_eq!(
            attachment_target("horizontal", &a, &slots, &[0.0; 3]),
            Some(1200.0)
        );
    }

    #[test]
    fn spherical_head_occupies_half_inner_radius_plus_flange() {
        let comps = vec![MainComponent {
            id: "head_1".into(),
            kind: "spherical_head".into(),
            component: "C_head_1".into(),
            params:
                json!({ "diameter_basis": "ID", "diameter_mm": 2400.0, "straight_flange_mm": 25.0 })
                    .as_object()
                    .cloned()
                    .unwrap(),
            extra: Map::new(),
        }];
        let slots = layout(&comps).unwrap();
        assert_eq!(slots[0].length_mm, 1225.0);
    }
}
