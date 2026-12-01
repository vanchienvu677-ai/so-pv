//! 标准人孔（HG/T 21518~21524-2014 / NB/T 47021-2012）—— `insert-manhole`。
//!
//! 支持挂在筒节（径向）或椭圆封头（轴向中心/偏心）上，
//! 自动按标准尺寸生成筒节颈 + 法兰盘 + 人孔盖板 + 可选回转吊柱（davit）。

use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::geometry::{create_component, radial_dir};
use crate::schema::{Attachment, Weld};
use crate::store::{self, cmd};
use crate::topology;
use serde::Deserialize;
use serde_json::{json, Map, Value};

#[derive(Debug, Deserialize)]
struct ManholeInput {
    parent_id: String,
    #[serde(default)]
    standard: Option<String>,
    #[serde(default)]
    dn: Option<f64>,
    #[serde(default)]
    pressure_rating: Option<String>,
    #[serde(default)]
    tag: Option<String>,
    #[serde(default)]
    angle_deg: f64,
    #[serde(default)]
    axial_pos_mm: Option<f64>,
    #[serde(default)]
    axial_ref: Option<String>,
    #[serde(default)]
    radial_offset_mm: Option<f64>,
    #[serde(default)]
    projection_mm: Option<f64>,
    #[serde(default)]
    neck_thickness_mm: Option<f64>,
    #[serde(default)]
    with_davit: Option<bool>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

pub fn insert(raw: &Value) -> Result<Value, PluginError> {
    let input: ManholeInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;

    let dn = input.dn.unwrap_or(500.0);
    if !(350.0..=800.0).contains(&dn) {
        return Err(invalid(
            "dn",
            "人孔公称直径 DN 需在 350 ~ 800 mm 之间（常用 450/500/600）",
        ));
    }
    if !(0.0..360.0).contains(&input.angle_deg) {
        return Err(invalid("angle_deg", "方位角需在 0° ~ 360° 之间"));
    }
    let std_name = input
        .standard
        .as_deref()
        .unwrap_or("HG/T 21518-2014")
        .to_string();
    let rating = input
        .pressure_rating
        .as_deref()
        .unwrap_or("PN16")
        .to_string();
    let od = catalog::pipe_od(dn, "B").unwrap_or(dn + 20.0);
    let wall = input.neck_thickness_mm.unwrap_or(10.0);
    if !(4.0..=40.0).contains(&wall) {
        return Err(invalid(
            "neck_thickness_mm",
            "人孔筒节壁厚需在 4 ~ 40 mm 之间",
        ));
    }
    let projection = input.projection_mm.unwrap_or(250.0);
    if !(120.0..=1200.0).contains(&projection) {
        return Err(invalid(
            "projection_mm",
            "人孔外伸高度需在 120 ~ 1200 mm 之间",
        ));
    }
    let with_davit = input.with_davit.unwrap_or(true);
    let flg = catalog::flange_dims(&std_name, &rating, dn, od);
    let cover_thk = (flg.thickness_mm * 0.85).max(16.0).round();

    let mut doc = store::open(input.if_revision)?;
    let (parent_kind, slot, di, t_parent, head_dir, parent_grade) = {
        let assembly = doc.assembly().cloned().unwrap_or_default();
        let slots =
            topology::layout(&assembly.main_components).map_err(|e| invalid("assembly", e))?;
        let comp = assembly
            .main_components
            .iter()
            .find(|c| c.id == input.parent_id)
            .ok_or_else(|| invalid("parent_id", format!("找不到父主构件 {}", input.parent_id)))?;
        if comp.kind != "shell" && comp.kind != "elliptical_head" {
            return Err(invalid(
                "parent_id",
                "人孔支持挂在筒节（shell）或椭圆封头（elliptical_head）上",
            ));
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
        let dir = comp
            .params
            .get("direction")
            .and_then(|v| v.as_str())
            .unwrap_or("+X")
            .to_string();
        let pg = comp
            .params
            .get("material")
            .and_then(|v| v.as_str())
            .unwrap_or("Q345R")
            .to_string();
        (comp.kind.clone(), slot, di, t, dir, pg)
    };

    let grade = input
        .material
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or(parent_grade);
    let host_material = catalog::host_material(&grade)?;

    let axial_ref = input.axial_ref.as_deref().unwrap_or("left_tl").to_string();
    let (base_pt, axis, x_abs, axial_pos_stored) = if parent_kind == "shell" {
        let pos = input.axial_pos_mm.unwrap_or(slot.length_mm / 2.0);
        if pos < 0.0 || pos > slot.length_mm {
            return Err(invalid(
                "axial_pos_mm",
                format!("轴向位置需在父筒节 0 ~ {:.1} mm 范围内", slot.length_mm),
            ));
        }
        let x = if axial_ref == "right_tl" {
            slot.end_mm() - pos
        } else {
            slot.start_mm + pos
        };
        let d = radial_dir(input.angle_deg);
        let r_out = di / 2.0 + t_parent;
        ([x, d[1] * r_out, d[2] * r_out], d, x, pos)
    } else {
        // 封头轴向人孔（中心或偏心）
        let offset = input.radial_offset_mm.unwrap_or(0.0);
        let r_max = (di / 2.0 - od / 2.0 - 20.0).max(0.0);
        if offset < 0.0 || offset > r_max {
            return Err(invalid(
                "radial_offset_mm",
                format!("封头偏心距需在 0 ~ {r_max:.1} mm 之间"),
            ));
        }
        let sign = if head_dir.eq_ignore_ascii_case("-X") {
            -1.0
        } else {
            1.0
        };
        let d_rad = radial_dir(input.angle_deg);
        let a = di / 2.0 + t_parent;
        let b = di / 4.0 + t_parent;
        let h2 = slot.length_mm - di / 4.0;
        let ell_x = b * (1.0 - (offset / a).powi(2)).max(0.0).sqrt();
        let tangent_x = if sign < 0.0 {
            slot.end_mm()
        } else {
            slot.start_mm
        };
        let x_surf = tangent_x + sign * (h2 + ell_x);
        (
            [x_surf, d_rad[1] * offset, d_rad[2] * offset],
            [sign, 0.0, 0.0],
            x_surf,
            0.0,
        )
    };

    let id = doc.next_id("manhole");
    let tag = input.tag.clone().unwrap_or_else(|| {
        let n = doc
            .assembly()
            .map(|a| {
                a.attachments
                    .iter()
                    .filter(|t| t.params.get("is_manhole").and_then(|v| v.as_bool()) == Some(true))
                    .count()
                    + 1
            })
            .unwrap_or(1);
        format!("M{n}")
    });
    control::progress(0.2, &format!("创建人孔 {tag}：{std_name} DN{dn:.0}"));

    let (_comp_id, comp_name, body) = create_component(&format!("MANHOLE_{tag}_DN{dn:.0}"))?;
    let preview = store::is_preview();

    let neck_h = (projection - flg.thickness_mm - cover_thk).max(60.0);
    let pt_along = |dist: f64| {
        [
            base_pt[0] + axis[0] * dist,
            base_pt[1] + axis[1] * dist,
            base_pt[2] + axis[2] * dist,
        ]
    };

    // 1) 人孔短节
    cmd(
        "solid.cylinder",
        json!({
            "radius": od / 2.0,
            "height": neck_h + 2.0,
            "base": base_pt,
            "axis": axis,
            "operation": "new",
            "body_name": body,
        }),
    )?;

    if !preview {
        // 切除短节内孔
        cmd(
            "solid.cylinder",
            json!({
                "radius": od / 2.0 - wall,
                "height": neck_h + 30.0,
                "base": pt_along(-10.0),
                "axis": axis,
                "operation": "cut",
                "targets": [body],
            }),
        )?;

        // 2) 法兰盘（贴短节外端）
        let flg_body = format!("{body}_flg");
        cmd(
            "solid.cylinder",
            json!({
                "radius": flg.od_mm / 2.0,
                "height": flg.thickness_mm,
                "base": pt_along(neck_h),
                "axis": axis,
                "operation": "new",
                "body_name": flg_body,
            }),
        )?;
        cmd(
            "solid.cylinder",
            json!({
                "radius": od / 2.0 - wall,
                "height": flg.thickness_mm + 20.0,
                "base": pt_along(neck_h - 10.0),
                "axis": axis,
                "operation": "cut",
                "targets": [flg_body],
            }),
        )?;
        cmd(
            "solid.combine",
            json!({
                "target": body,
                "tools": [flg_body],
                "operation": "join",
                "keep_tools": false,
            }),
        )?;

        // 3) 人孔盖板
        let cover_body = format!("{body}_cover");
        cmd(
            "solid.cylinder",
            json!({
                "radius": flg.od_mm / 2.0,
                "height": cover_thk,
                "base": pt_along(neck_h + flg.thickness_mm - 1.0),
                "axis": axis,
                "operation": "new",
                "body_name": cover_body,
            }),
        )?;
        let raised_face = format!("{cover_body}_rf");
        cmd(
            "solid.cylinder",
            json!({
                "radius": flg.rf_od_mm / 2.0,
                "height": 3.0,
                "base": pt_along(neck_h + flg.thickness_mm - 1.0 + cover_thk - 3.0),
                "axis": axis,
                "operation": "new",
                "body_name": raised_face,
            }),
        )?;
        cmd(
            "solid.combine",
            json!({
                "target": cover_body,
                "tools": [raised_face],
                "operation": "join",
                "keep_tools": false,
            }),
        )?;
        cmd(
            "solid.combine",
            json!({
                "target": body,
                "tools": [cover_body],
                "operation": "join",
                "keep_tools": false,
            }),
        )?;

        // 4) 回转吊柱（可选）
        if with_davit {
            let perp = if axis[0].abs() < 0.9 {
                [1.0, 0.0, 0.0]
            } else {
                [0.0, 1.0, 0.0]
            };
            let r_davit = flg.od_mm / 2.0 + 35.0;
            let davit_base = [
                base_pt[0] + axis[0] * (neck_h * 0.4) + perp[0] * r_davit,
                base_pt[1] + axis[1] * (neck_h * 0.4) + perp[1] * r_davit,
                base_pt[2] + axis[2] * (neck_h * 0.4) + perp[2] * r_davit,
            ];
            let davit_body = format!("{body}_davit");
            cmd(
                "solid.cylinder",
                json!({
                    "radius": 18.0,
                    "height": projection * 0.75 + 60.0,
                    "base": davit_base,
                    "axis": axis,
                    "operation": "new",
                    "body_name": davit_body,
                }),
            )?;
            cmd(
                "solid.combine",
                json!({
                    "target": body,
                    "tools": [davit_body],
                    "operation": "join",
                    "touching": "one_body",
                    "keep_tools": false,
                }),
            )?;
        }

        cmd(
            "material.assign",
            json!({ "bodies": [body], "material": host_material }),
        )?;
    }

    let mut params = Map::new();
    params.insert("is_manhole".into(), json!(true));
    params.insert("tag".into(), json!(tag));
    params.insert("standard".into(), json!(std_name));
    params.insert("dn".into(), json!(dn));
    params.insert("pipe_od_mm".into(), json!(od));
    params.insert("pipe_thickness_mm".into(), json!(wall));
    params.insert("flange_od_mm".into(), json!(flg.od_mm));
    params.insert("flange_thickness_mm".into(), json!(flg.thickness_mm));
    params.insert("flange_rf_od_mm".into(), json!(flg.rf_od_mm));
    params.insert("cover_thickness_mm".into(), json!(cover_thk));
    params.insert("pressure_rating".into(), json!(rating));
    params.insert("with_davit".into(), json!(with_davit));
    params.insert("axial_ref".into(), json!(axial_ref));
    params.insert("axial_pos_mm".into(), json!(axial_pos_stored));
    params.insert("angle_deg".into(), json!(input.angle_deg));
    params.insert("projection_mm".into(), json!(projection));
    params.insert("inner_protrusion_mm".into(), json!(0.0));
    params.insert("material".into(), json!(grade));
    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));
    params.insert("abs_x_mm".into(), json!(x_abs));
    params.insert("opening".into(), json!("not_cut"));

    {
        let assembly = doc.assembly_mut();
        assembly.attachments.push(Attachment {
            id: id.clone(),
            kind: "nozzle_manhole".into(),
            parent_id: Some(input.parent_id.clone()),
            component: Some(comp_name.clone()),
            params,
            extra: Map::new(),
        });
        let weld_id = doc.next_id("w_manhole");
        doc.assembly_mut().welds.push(Weld {
            id: weld_id,
            kind: "nozzle".into(),
            joint: None,
            component_id: None,
            attachment_id: Some(id.clone()),
            angle_deg: None,
            detection_ratio_pct: None,
            grade: None,
            extra: Map::new(),
        });
    }

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": "manhole",
        "id": id,
        "tag": tag,
        "standard": std_name,
        "dn": dn,
        "parent_id": input.parent_id,
        "component": comp_name,
        "body": body,
        "x_mm": x_abs,
        "flange_od_mm": flg.od_mm,
        "data_revision": revision,
    }))
}
