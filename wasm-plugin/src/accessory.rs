//! 通用必配标准附件 —— `insert-accessory`：
//! 1. 吊耳（`lifting_lug`，HG/T 21574-2018 SP 板式 / TPB 顶板式，带吊孔与垫板）
//! 2. 铭牌及支架（`nameplate`，140×100 mm 铭牌 + 保温支架）
//! 3. 接地板（`earthing_lug`，50×50×8 mm 不锈钢接地耳板）

use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::geometry::{create_component, radial_dir};
use crate::schema::Attachment;
use crate::store::{self, cmd};
use crate::topology;
use serde::Deserialize;
use serde_json::{json, Map, Value};

#[derive(Debug, Deserialize)]
struct AccessoryInput {
    parent_id: String,
    accessory_type: String,
    #[serde(default)]
    lug_style: Option<String>,
    #[serde(default)]
    load_ton: Option<f64>,
    #[serde(default)]
    angle_deg: f64,
    #[serde(default)]
    axial_pos_mm: Option<f64>,
    #[serde(default)]
    axial_ref: Option<String>,
    #[serde(default)]
    standoff_mm: Option<f64>,
    #[serde(default)]
    dn: Option<f64>,
    #[serde(default)]
    center_distance_mm: Option<f64>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

fn extrude_radial_plate(
    sk_name: &str,
    r_in: f64,
    r_out: f64,
    half_tangential: f64,
    angle_deg: f64,
    x_start: f64,
    x_len: f64,
    operation: &str,
    body: &str,
) -> Result<(), PluginError> {
    let d = radial_dir(angle_deg);
    let t = [0.0, d[2], -d[1]];
    let pt = |r: f64, s: f64| [d[1] * r + t[1] * s, d[2] * r + t[2] * s];
    let pts = vec![
        pt(r_in, -half_tangential),
        pt(r_out, -half_tangential),
        pt(r_out, half_tangential),
        pt(r_in, half_tangential),
    ];
    cmd("sketch.create", json!({ "plane": "YZ", "name": sk_name }))?;
    cmd("sketch.line", json!({ "points": pts, "closed": true }))?;
    let mut args = json!({
        "sketch": sk_name,
        "distance": x_len,
        "direction": "positive",
        "operation": operation,
    });
    if operation == "new" {
        args["body_name"] = json!(body);
    } else {
        args["targets"] = json!([body]);
    }
    if x_start.abs() > 1e-9 {
        args["start_offset"] = json!(x_start);
    }
    cmd("solid.extrude", args)?;
    Ok(())
}

pub fn insert(raw: &Value) -> Result<Value, PluginError> {
    let input: AccessoryInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;

    let atype = input.accessory_type.trim().to_ascii_lowercase();
    if !matches!(atype.as_str(), "lifting_lug" | "nameplate" | "earthing_lug" | "sight_glass" | "level_gauge") {
        return Err(invalid(
            "accessory_type",
            "附件类型只能是 lifting_lug（吊耳）/ nameplate（铭牌及支架）/ earthing_lug（接地板）",
        ));
    }
    if !(0.0..360.0).contains(&input.angle_deg) {
        return Err(invalid("angle_deg", "方位角需在 0° ~ 360° 之间"));
    }

    let mut doc = store::open(input.if_revision)?;
    let (slot, di, t_shell) = {
        let assembly = doc.assembly().cloned().unwrap_or_default();
        let slots =
            topology::layout(&assembly.main_components).map_err(|e| invalid("assembly", e))?;
        let comp = assembly
            .main_components
            .iter()
            .find(|c| c.id == input.parent_id)
            .ok_or_else(|| invalid("parent_id", format!("找不到父主构件 {}", input.parent_id)))?;
        if comp.kind != "shell" {
            return Err(invalid(
                "parent_id",
                "通用附件当前只支持挂在筒节（shell）上",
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
        (slot, di, t)
    };

    let axial_ref = input.axial_ref.as_deref().unwrap_or("left_tl").to_string();
    let axial_pos = input.axial_pos_mm.unwrap_or(slot.length_mm * 0.5);
    if axial_pos < 0.0 || axial_pos > slot.length_mm {
        return Err(invalid(
            "axial_pos_mm",
            format!("轴向位置需在父筒节 0 ~ {:.1} mm 范围内", slot.length_mm),
        ));
    }
    let x_abs = if axial_ref == "right_tl" {
        slot.end_mm() - axial_pos
    } else {
        slot.start_mm + axial_pos
    };
    let r_out = di / 2.0 + t_shell;
    let d = radial_dir(input.angle_deg);

    let default_mat = match atype.as_str() {
        "earthing_lug" | "nameplate" => "S30408",
        _ => "Q345R",
    };
    let grade = input.material.as_deref().unwrap_or(default_mat);
    let host_material = catalog::host_material(grade)?;
    let preview = store::is_preview();

    let id = doc.next_id(&atype);
    let mut params = Map::new();
    params.insert("accessory_type".into(), json!(atype));
    params.insert("angle_deg".into(), json!(input.angle_deg));
    params.insert("axial_ref".into(), json!(axial_ref));
    params.insert("axial_pos_mm".into(), json!(axial_pos));
    params.insert("abs_x_mm".into(), json!(x_abs));
    params.insert("material".into(), json!(grade));

    let (comp_name, body, spec_str) = match atype.as_str() {
        "lifting_lug" => {
            let style = input
                .lug_style
                .as_deref()
                .unwrap_or("SP")
                .trim()
                .to_ascii_uppercase();
            let load_t = input.load_ton.unwrap_or(5.0);
            if !(0.5..=200.0).contains(&load_t) {
                return Err(invalid("load_ton", "吊耳额定起重量需在 0.5 ~ 200 t 之间"));
            }
            let dims = catalog::lifting_lug_dims_for(&style, load_t);
            control::progress(0.2, &format!("创建吊耳 {id}：{style}-{load_t:.1}t"));
            let (comp_id, cname, bname) = create_component(&format!("LUG_{style}_{load_t:.0}T"))?;

            // 耳板主体（法向沿切向厚度，径向伸出 height，轴向宽 width）
            extrude_radial_plate(
                &format!("Sk_Lug_{comp_id}"),
                r_out - 2.0,
                r_out + dims.height_mm,
                dims.thickness_mm / 2.0,
                input.angle_deg,
                x_abs - dims.width_mm / 2.0,
                dims.width_mm,
                "new",
                &bname,
            )?;

            if !preview {
                // SP 板式吊耳补贴壁垫板；TPB 顶板式吊耳补水平顶板
                if style == "TPB" {
                    extrude_radial_plate(
                        &format!("Sk_LugTop_{comp_id}"),
                        r_out + dims.height_mm - dims.thickness_mm,
                        r_out + dims.height_mm + 4.0,
                        dims.thickness_mm * 1.8,
                        input.angle_deg,
                        x_abs - dims.width_mm * 0.65,
                        dims.width_mm * 1.3,
                        "join",
                        &bname,
                    )?;
                } else {
                    extrude_radial_plate(
                        &format!("Sk_LugPad_{comp_id}"),
                        r_out - 2.0,
                        r_out + dims.pad_thk_mm,
                        dims.thickness_mm * 2.5,
                        input.angle_deg,
                        x_abs - dims.pad_width_mm / 2.0,
                        dims.pad_width_mm,
                        "join",
                        &bname,
                    )?;
                }
                // 切吊装销孔（沿切向穿透耳板）
                let tang = [0.0, d[2], -d[1]];
                let r_hole = r_out + dims.height_mm * 0.62;
                let hole_base = [
                    x_abs,
                    d[1] * r_hole - tang[1] * (dims.thickness_mm + 20.0),
                    d[2] * r_hole - tang[2] * (dims.thickness_mm + 20.0),
                ];
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": dims.hole_dia_mm / 2.0,
                        "height": dims.thickness_mm * 2.0 + 40.0,
                        "base": hole_base,
                        "axis": tang,
                        "operation": "cut",
                        "targets": [bname],
                    }),
                )?;
            }
            params.insert("lug_style".into(), json!(style));
            params.insert("load_ton".into(), json!(load_t));
            params.insert("standard".into(), json!("HG/T 21574-2018"));
            (cname, bname, format!("{style}-{load_t:.1}t"))
        }
        "nameplate" => {
            let standoff = input.standoff_mm.unwrap_or(100.0);
            if !(20.0..=300.0).contains(&standoff) {
                return Err(invalid(
                    "standoff_mm",
                    "铭牌支架伸出高度需在 20 ~ 300 mm 之间",
                ));
            }
            control::progress(0.2, &format!("创建铭牌及支架 {id}"));
            let (comp_id, cname, bname) = create_component("NAMEPLATE")?;
            // 支架腿
            extrude_radial_plate(
                &format!("Sk_NpLeg_{comp_id}"),
                r_out - 2.0,
                r_out + standoff,
                40.0,
                input.angle_deg,
                x_abs - 50.0,
                100.0,
                "new",
                &bname,
            )?;
            if !preview {
                // 铭牌面板（140×100×4）
                extrude_radial_plate(
                    &format!("Sk_NpFace_{comp_id}"),
                    r_out + standoff - 1.0,
                    r_out + standoff + 4.0,
                    50.0,
                    input.angle_deg,
                    x_abs - 70.0,
                    140.0,
                    "join",
                    &bname,
                )?;
            }
            params.insert("standoff_mm".into(), json!(standoff));
            (cname, bname, format!("铭牌支架 H={standoff:.0}"))
        }
        "sight_glass" => {
            let dn = input.dn.unwrap_or(80.0);
            let sdims = catalog::sight_glass_dims(dn);
            control::progress(0.2, &format!("创建带颈视镜 {id}：NB/T 47017 DN{dn:.0}"));
            let (_cid, cname, bname) = create_component(&format!("SIGHT_GLASS_DN{dn:.0}"))?;
            let base_pt = [x_abs, d[1] * r_out, d[2] * r_out];
            cmd("solid.cylinder", json!({
                "radius": sdims.pipe_od_mm / 2.0,
                "height": sdims.neck_height_mm,
                "base": base_pt,
                "axis": d,
                "operation": "new",
                "body_name": bname,
            }))?;
            if !preview {
                let flg_b = format!("{bname}_flg");
                cmd("solid.cylinder", json!({
                    "radius": sdims.od_mm / 2.0,
                    "height": sdims.total_height_mm - sdims.neck_height_mm,
                    "base": [base_pt[0] + d[0] * sdims.neck_height_mm, base_pt[1] + d[1] * sdims.neck_height_mm, base_pt[2] + d[2] * sdims.neck_height_mm],
                    "axis": d,
                    "operation": "new",
                    "body_name": flg_b,
                }))?;
                cmd("solid.combine", json!({
                    "target": bname,
                    "tools": [flg_b],
                    "operation": "join",
                    "keep_tools": false,
                }))?;
            }
            params.insert("dn".into(), json!(dn));
            params.insert("od_mm".into(), json!(sdims.od_mm));
            params.insert("bolt_circle_mm".into(), json!(sdims.bolt_circle_mm));
            params.insert("bolt_count".into(), json!(sdims.bolt_count));
            params.insert("standard".into(), json!("NB/T 47017-2011"));
            (cname, bname, format!("视镜 DN{dn:.0}"))
        }
        "level_gauge" => {
            let dn = input.dn.unwrap_or(20.0);
            let cdist = input.center_distance_mm.unwrap_or(800.0).clamp(150.0, 6000.0);
            let pipe_od = catalog::pipe_od(dn, "A").unwrap_or(26.9);
            control::progress(0.2, &format!("创建液位计 {id}：L={cdist:.0} DN{dn:.0}"));
            let (_cid, cname, bname) = create_component(&format!("LEVEL_GAUGE_L{cdist:.0}"))?;
            let x1 = x_abs - cdist / 2.0;
            let x2 = x_abs + cdist / 2.0;
            // 下接管
            cmd("solid.cylinder", json!({
                "radius": pipe_od / 2.0,
                "height": 150.0,
                "base": [x1, d[1] * r_out, d[2] * r_out],
                "axis": d,
                "operation": "new",
                "body_name": bname,
            }))?;
            if !preview {
                // 上接管
                let top_b = format!("{bname}_top");
                cmd("solid.cylinder", json!({
                    "radius": pipe_od / 2.0,
                    "height": 150.0,
                    "base": [x2, d[1] * r_out, d[2] * r_out],
                    "axis": d,
                    "operation": "new",
                    "body_name": top_b,
                }))?;
                // 液位计主体柱
                let col_b = format!("{bname}_col");
                let r_col = r_out + 150.0;
                cmd("solid.cylinder", json!({
                    "radius": 30.0,
                    "height": cdist + 160.0,
                    "base": [x1 - 80.0, d[1] * r_col, d[2] * r_col],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": col_b,
                }))?;
                cmd("solid.combine", json!({
                    "target": bname,
                    "tools": [top_b, col_b],
                    "operation": "join",
                    "touching": "one_body",
                    "keep_tools": false,
                }))?;
            }
            params.insert("dn".into(), json!(dn));
            params.insert("center_distance_mm".into(), json!(cdist));
            params.insert("standard".into(), json!("HG 21588~21590 / HG/T 21584"));
            (cname, bname, format!("液位计 L={cdist:.0} DN{dn:.0}"))
        }
        "earthing_lug" => {
            control::progress(0.2, &format!("创建接地板 {id}"));
            let (comp_id, cname, bname) = create_component("EARTHING_LUG")?;
            extrude_radial_plate(
                &format!("Sk_Earth_{comp_id}"),
                r_out - 2.0,
                r_out + 55.0,
                4.0,
                input.angle_deg,
                x_abs - 25.0,
                50.0,
                "new",
                &bname,
            )?;
            (cname, bname, "接地板 50×50×8".to_string())
        }
        _ => unreachable!(),
    };

    if !preview {
        cmd(
            "material.assign",
            json!({ "bodies": [body], "material": host_material }),
        )?;
    }

    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));

    doc.assembly_mut().attachments.push(Attachment {
        id: id.clone(),
        kind: atype.clone(),
        parent_id: Some(input.parent_id.clone()),
        component: Some(comp_name.clone()),
        params,
        extra: Map::new(),
    });

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": atype,
        "id": id,
        "parent_id": input.parent_id,
        "component": comp_name,
        "body": body,
        "x_mm": x_abs,
        "spec": spec_str,
        "data_revision": revision,
    }))
}
