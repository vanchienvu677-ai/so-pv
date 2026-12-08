//! 通用必配标准附件 —— `insert-accessory`：
//! 1. 吊耳（`lifting_lug`，HG/T 21574-2018 SP 板式 / TPB 顶板式，带吊孔与垫板）
//! 2. 铭牌及支架（`nameplate`，140×100 mm 铭牌 + 保温支架）
//! 3. 接地板（`earthing_lug`，50×50×8 mm 不锈钢接地耳板）

use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::geometry::{create_component, radial_dir};
use crate::parent_resolve::{head_outer_surface_x, resolve_axial_x, resolve_parent};
use std::f64::consts::PI;
use crate::schema::Attachment;
use crate::store::{self, cmd};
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
    pn_bar: Option<u32>,
    #[serde(default)]
    platform_width_mm: Option<f64>,
    #[serde(default)]
    platform_arc_deg: Option<f64>,
    #[serde(default)]
    ladder_length_mm: Option<f64>,
    #[serde(default)]
    with_cage: Option<bool>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

fn cut_bolt_ring(
    body: &str,
    center: [f64; 3],
    axis: [f64; 3],
    u_vec: [f64; 3],
    v_vec: [f64; 3],
    bolt_circle_r: f64,
    hole_r: f64,
    count: usize,
    cut_height: f64,
) -> Result<(), PluginError> {
    let n = count.max(4);
    let base_off = [
        center[0] - axis[0] * 4.0,
        center[1] - axis[1] * 4.0,
        center[2] - axis[2] * 4.0,
    ];
    for i in 0..n {
        let th = 2.0 * PI * (i as f64 + 0.5) / (n as f64);
        let hb = [
            base_off[0] + bolt_circle_r * (th.cos() * u_vec[0] + th.sin() * v_vec[0]),
            base_off[1] + bolt_circle_r * (th.cos() * u_vec[1] + th.sin() * v_vec[1]),
            base_off[2] + bolt_circle_r * (th.cos() * u_vec[2] + th.sin() * v_vec[2]),
        ];
        cmd(
            "solid.cylinder",
            json!({
                "radius": hole_r,
                "height": cut_height + 8.0,
                "base": hb,
                "axis": axis,
                "operation": "cut",
                "targets": [body],
            }),
        )?;
    }
    Ok(())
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
    if !matches!(atype.as_str(), "lifting_lug" | "nameplate" | "earthing_lug" | "sight_glass" | "level_gauge" | "safety_valve" | "breather_valve" | "flame_arrestor" | "platform" | "ladder") {
        return Err(invalid(
            "accessory_type",
            "附件类型仅支持 lifting_lug / nameplate / earthing_lug / sight_glass / level_gauge / safety_valve / breather_valve / flame_arrestor / platform / ladder",
        ));
    }
    if !(0.0..360.0).contains(&input.angle_deg) {
        return Err(invalid("angle_deg", "方位角需在 0° ~ 360° 之间"));
    }

    let mut doc = store::open(input.if_revision)?;
    let (parent, _) = resolve_parent(
        &doc,
        &input.parent_id,
        &["shell", "elliptical_head", "spherical_head", "dished_head", "flat_head"],
        "通用附件支持挂在筒节（shell）或封头（elliptical/spherical/dished/flat）上",
    )?;
    let di = parent.di_mm;
    let t_shell = parent.thickness_mm;
    let axial_ref = input.axial_ref.as_deref().unwrap_or("left_tl").to_string();
    let is_head = parent.kind != "shell";
    let (axial_pos, x_abs, r_out, d, mount_base) = if is_head {
        let sign = if parent.direction.eq_ignore_ascii_case("-X") { -1.0 } else { 1.0 };
        let x_surf = head_outer_surface_x(&parent, 0.0);
        (0.0, x_surf, di / 2.0 + t_shell, [sign, 0.0, 0.0], [x_surf, 0.0, 0.0])
    } else {
        let pos = input.axial_pos_mm.unwrap_or(parent.slot.length_mm * 0.5);
        let x = resolve_axial_x(&parent.slot, &axial_ref, pos, "父筒节")?;
        let r = di / 2.0 + t_shell;
        let dir = radial_dir(input.angle_deg);
        (pos, x, r, dir, [x, dir[1] * r, dir[2] * r])
    };
    let ref_v = if d[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let u_raw = [
        d[1] * ref_v[2] - d[2] * ref_v[1],
        d[2] * ref_v[0] - d[0] * ref_v[2],
        d[0] * ref_v[1] - d[1] * ref_v[0],
    ];
    let ul = (u_raw[0] * u_raw[0] + u_raw[1] * u_raw[1] + u_raw[2] * u_raw[2]).sqrt().max(1e-9);
    let u = [u_raw[0] / ul, u_raw[1] / ul, u_raw[2] / ul];
    let v = [
        d[1] * u[2] - d[2] * u[1],
        d[2] * u[0] - d[0] * u[2],
        d[0] * u[1] - d[1] * u[0],
    ];

    let default_mat = match atype.as_str() {
        "earthing_lug" | "nameplate" => "S30408",
        "platform" | "ladder" => "Q235B",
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
            if style == "AX" {
                let ax = catalog::ax_trunnion_lug_dims(load_t);
                control::progress(0.2, &format!("创建轴式吊耳 {id}：AX-{load_t:.1}t"));
                let (_cid, cname, bname) = create_component(&format!("LUG_AX_{load_t:.0}T"))?;
                let base_pt = [x_abs, d[1] * (r_out - 4.0), d[2] * (r_out - 4.0)];
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": ax.pipe_od_mm * 0.5,
                        "height": ax.length_l_mm + 4.0,
                        "base": base_pt,
                        "axis": d,
                        "operation": "new",
                        "body_name": bname,
                    }),
                )?;
                if !preview {
                    // 端部挡板 + 贴壁圆形加强垫板
                    let end_b = format!("{bname}_end");
                    let end_pt = [
                        x_abs,
                        d[1] * (r_out + ax.length_l_mm - ax.end_plate_thk_mm),
                        d[2] * (r_out + ax.length_l_mm - ax.end_plate_thk_mm),
                    ];
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": ax.end_plate_od_mm * 0.5,
                            "height": ax.end_plate_thk_mm,
                            "base": end_pt,
                            "axis": d,
                            "operation": "new",
                            "body_name": end_b,
                        }),
                    )?;
                    let pad_b = format!("{bname}_pad");
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": ax.pad_od_mm * 0.5,
                            "height": ax.pad_thk_mm + 4.0,
                            "base": base_pt,
                            "axis": d,
                            "operation": "new",
                            "body_name": pad_b,
                        }),
                    )?;
                    cmd(
                        "solid.combine",
                        json!({
                            "target": bname,
                            "tools": [end_b, pad_b],
                            "operation": "join",
                            "keep_tools": false,
                        }),
                    )?;
                }
                params.insert("lug_style".into(), json!("AX"));
                params.insert("load_ton".into(), json!(load_t));
                params.insert("pipe_od_mm".into(), json!(ax.pipe_od_mm));
                params.insert("length_l_mm".into(), json!(ax.length_l_mm));
                params.insert("standard".into(), json!("HG/T 21574-2018"));
                (cname, bname, format!("AX-{load_t:.1}t Ø{:.0}×L{:.0}", ax.pipe_od_mm, ax.length_l_mm))
            } else {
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
            let base_pt = mount_base;
            let flg_h = (sdims.total_height_mm - sdims.neck_height_mm).max(18.0);
            cmd("solid.cylinder", json!({
                "radius": sdims.pipe_od_mm / 2.0,
                "height": sdims.neck_height_mm + 2.0,
                "base": base_pt,
                "axis": d,
                "operation": "new",
                "body_name": bname,
            }))?;
            if !preview {
                let flg_b = format!("{bname}_flg");
                cmd("solid.cylinder", json!({
                    "radius": sdims.od_mm / 2.0,
                    "height": flg_h,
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
                // 视镜通孔视窗
                cmd("solid.cylinder", json!({
                    "radius": (dn * 0.44).max(16.0),
                    "height": sdims.total_height_mm + 24.0,
                    "base": [base_pt[0] - d[0] * 10.0, base_pt[1] - d[1] * 10.0, base_pt[2] - d[2] * 10.0],
                    "axis": d,
                    "operation": "cut",
                    "targets": [bname],
                }))?;
                // 均布视镜压盖螺栓孔
                let r_bc = sdims.bolt_circle_mm * 0.5;
                let z0 = [
                    base_pt[0] + d[0] * (sdims.neck_height_mm - 6.0),
                    base_pt[1] + d[1] * (sdims.neck_height_mm - 6.0),
                    base_pt[2] + d[2] * (sdims.neck_height_mm - 6.0),
                ];
                for i in 0..sdims.bolt_count {
                    let th = 2.0 * PI * (i as f64) / (sdims.bolt_count.max(1) as f64);
                    let hb = [
                        z0[0] + r_bc * (th.cos() * u[0] + th.sin() * v[0]),
                        z0[1] + r_bc * (th.cos() * u[1] + th.sin() * v[1]),
                        z0[2] + r_bc * (th.cos() * u[2] + th.sin() * v[2]),
                    ];
                    cmd("solid.cylinder", json!({
                        "radius": 9.0,
                        "height": flg_h + 16.0,
                        "base": hb,
                        "axis": d,
                        "operation": "cut",
                        "targets": [bname],
                    }))?;
                }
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
                let flg1_b = format!("{bname}_flg1");
                cmd("solid.cylinder", json!({
                    "radius": 47.5,
                    "height": 14.0,
                    "base": [x1, d[1] * (r_out + 110.0), d[2] * (r_out + 110.0)],
                    "axis": d,
                    "operation": "new",
                    "body_name": flg1_b,
                }))?;
                let flg2_b = format!("{bname}_flg2");
                cmd("solid.cylinder", json!({
                    "radius": 47.5,
                    "height": 14.0,
                    "base": [x2, d[1] * (r_out + 110.0), d[2] * (r_out + 110.0)],
                    "axis": d,
                    "operation": "new",
                    "body_name": flg2_b,
                }))?;
                cmd("solid.combine", json!({
                    "target": bname,
                    "tools": [top_b, col_b, flg1_b, flg2_b],
                    "operation": "join",
                    "touching": "one_body",
                    "keep_tools": false,
                }))?;
                // 液位计上下配对法兰均布 4×Ø14 螺栓孔（K=65）
                cut_bolt_ring(&bname, [x1, d[1] * (r_out + 110.0), d[2] * (r_out + 110.0)], d, u, v, 32.5, 7.0, 4, 14.0)?;
                cut_bolt_ring(&bname, [x2, d[1] * (r_out + 110.0), d[2] * (r_out + 110.0)], d, u, v, 32.5, 7.0, 4, 14.0)?;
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
            if !preview {
                let tang = [0.0, d[2], -d[1]];
                let r_h = r_out + 32.0;
                cmd("solid.cylinder", json!({
                    "radius": 6.0,
                    "height": 30.0,
                    "base": [x_abs, d[1] * r_h - tang[1] * 15.0, d[2] * r_h - tang[2] * 15.0],
                    "axis": tang,
                    "operation": "cut",
                    "targets": [bname],
                }))?;
            }
            (cname, bname, "接地板 50×50×8 (Ø12孔)".to_string())
        }
        "safety_valve" => {
            let dn = input.dn.unwrap_or(50.0).round() as u32;
            let pn = input.pn_bar.unwrap_or(16);
            let sv = crate::fittings_safety_data::find_safety_valve(dn, pn).ok_or_else(|| {
                invalid("dn", format!("GB/T 12243 未找到 DN{dn} PN{pn} 弹簧安全阀"))
            })?;
            control::progress(0.2, &format!("创建弹簧安全阀 {id}：{} DN{}×DN{}", sv.standard, sv.inlet_dn_mm, sv.outlet_dn_mm));
            let (_cid, cname, bname) = create_component(&format!("SAFETY_VALVE_DN{}", sv.inlet_dn_mm))?;
            let in_r = (sv.inlet_dn_mm as f64 * 0.55).max(18.0);
            let out_r = (sv.outlet_dn_mm as f64 * 0.55).max(24.0);
            let flg_in_r = (sv.inlet_dn_mm as f64 * 1.1 + 35.0).min(170.0);
            let flg_out_r = (sv.outlet_dn_mm as f64 * 1.05 + 35.0).min(195.0);
            // 入口法兰 + 入口颈
            cmd("solid.cylinder", json!({
                "radius": in_r,
                "height": sv.inlet_to_center_mm,
                "base": mount_base,
                "axis": d,
                "operation": "new",
                "body_name": bname,
            }))?;
            if !preview {
                let pt = |dist: f64| [mount_base[0] + d[0] * dist, mount_base[1] + d[1] * dist, mount_base[2] + d[2] * dist];
                let flg_in = format!("{bname}_fin");
                cmd("solid.cylinder", json!({ "radius": flg_in_r, "height": 20.0, "base": mount_base, "axis": d, "operation": "new", "body_name": flg_in }))?;
                // 上阀盖弹簧筒
                let bonnet = format!("{bname}_bonnet");
                let bonnet_h = (sv.inlet_to_center_mm * 1.45).max(160.0);
                cmd("solid.cylinder", json!({ "radius": in_r * 1.25, "height": bonnet_h, "base": pt(sv.inlet_to_center_mm - 10.0), "axis": d, "operation": "new", "body_name": bonnet }))?;
                // 侧出口管 + 出口法兰（沿 u 方向）
                let c_pt = pt(sv.inlet_to_center_mm);
                let out_pipe = format!("{bname}_out");
                cmd("solid.cylinder", json!({ "radius": out_r, "height": sv.outlet_to_center_mm, "base": c_pt, "axis": u, "operation": "new", "body_name": out_pipe }))?;
                let out_end = [c_pt[0] + u[0] * (sv.outlet_to_center_mm - 20.0), c_pt[1] + u[1] * (sv.outlet_to_center_mm - 20.0), c_pt[2] + u[2] * (sv.outlet_to_center_mm - 20.0)];
                let flg_out = format!("{bname}_fout");
                cmd("solid.cylinder", json!({ "radius": flg_out_r, "height": 20.0, "base": out_end, "axis": u, "operation": "new", "body_name": flg_out }))?;
                cmd("solid.combine", json!({
                    "target": bname,
                    "tools": [flg_in, bonnet, out_pipe, flg_out],
                    "operation": "join",
                    "keep_tools": false,
                }))?;
                let n_in = if sv.inlet_dn_mm >= 100 { 8 } else { 4 };
                let hr_in = if sv.inlet_dn_mm >= 50 { 9.0 } else { 7.0 };
                cut_bolt_ring(&bname, mount_base, d, u, v, flg_in_r * 0.76, hr_in, n_in, 20.0)?;
                let n_out = if sv.outlet_dn_mm >= 100 { 8 } else { 4 };
                let hr_out = if sv.outlet_dn_mm >= 50 { 9.0 } else { 7.0 };
                cut_bolt_ring(&bname, out_end, u, d, v, flg_out_r * 0.76, hr_out, n_out, 20.0)?;
            }
            params.insert("standard".into(), json!(sv.standard));
            params.insert("dn".into(), json!(sv.inlet_dn_mm));
            params.insert("outlet_dn_mm".into(), json!(sv.outlet_dn_mm));
            params.insert("pn_bar".into(), json!(sv.pn_bar));
            params.insert("mass_kg".into(), json!(sv.unit_weight_kg));
            (cname, bname, format!("{} DN{}×{} PN{}", sv.standard, sv.inlet_dn_mm, sv.outlet_dn_mm, sv.pn_bar))
        }
        "breather_valve" | "flame_arrestor" => {
            let is_br = atype == "breather_valve";
            let dkind = if is_br { "BREATHER" } else { "ARRESTOR" };
            let dn = input.dn.unwrap_or(100.0).round() as u32;
            let rec = crate::fittings_safety_data::find_breather_arrestor(dkind, dn).ok_or_else(|| {
                invalid("dn", format!("未找到 DN{dn} 规格"))
            })?;
            let label = if is_br { "呼吸阀" } else { "阻火器" };
            control::progress(0.2, &format!("创建{label} {id}：{} DN{}", rec.standard, rec.dn_mm));
            let (_cid, cname, bname) = create_component(&format!("{dkind}_DN{}", rec.dn_mm))?;
            let flg_r = (rec.dn_mm as f64 * 0.95 + 40.0).min(rec.outer_dia_mm * 0.5);
            let pt = |dist: f64| [mount_base[0] + d[0] * dist, mount_base[1] + d[1] * dist, mount_base[2] + d[2] * dist];
            // 底部法兰
            cmd("solid.cylinder", json!({ "radius": flg_r, "height": 22.0, "base": mount_base, "axis": d, "operation": "new", "body_name": bname }))?;
            if !preview {
                let mut tools = Vec::new();
                if is_br {
                    // 阀体 + 顶部防雨帽
                    let body_h = (rec.total_height_mm - 52.0).max(120.0);
                    let vb = format!("{bname}_vb");
                    cmd("solid.cylinder", json!({ "radius": rec.outer_dia_mm * 0.36, "height": body_h, "base": pt(20.0), "axis": d, "operation": "new", "body_name": vb }))?;
                    tools.push(vb);
                    let cap = format!("{bname}_cap");
                    cmd("solid.cylinder", json!({ "radius": rec.outer_dia_mm * 0.5, "height": 34.0, "base": pt(rec.total_height_mm - 34.0), "axis": d, "operation": "new", "body_name": cap }))?;
                    tools.push(cap);
                } else {
                    // 阻火芯壳体 + 顶部法兰
                    let core_h = (rec.total_height_mm - 44.0).max(80.0);
                    let core = format!("{bname}_core");
                    cmd("solid.cylinder", json!({ "radius": rec.outer_dia_mm * 0.5, "height": core_h, "base": pt(20.0), "axis": d, "operation": "new", "body_name": core }))?;
                    tools.push(core);
                    let top_f = format!("{bname}_topf");
                    cmd("solid.cylinder", json!({ "radius": flg_r, "height": 22.0, "base": pt(rec.total_height_mm - 22.0), "axis": d, "operation": "new", "body_name": top_f }))?;
                    tools.push(top_f);
                }
                cmd("solid.combine", json!({
                    "target": bname,
                    "tools": tools,
                    "operation": "join",
                    "keep_tools": false,
                }))?;
                let n_b = if rec.dn_mm >= 100 { 8 } else { 4 };
                let hr_b = if rec.dn_mm >= 50 { 9.0 } else { 7.0 };
                cut_bolt_ring(&bname, mount_base, d, u, v, flg_r * 0.78, hr_b, n_b, 22.0)?;
                if !is_br {
                    cut_bolt_ring(&bname, pt(rec.total_height_mm - 22.0), d, u, v, flg_r * 0.78, hr_b, n_b, 22.0)?;
                }
            }
            params.insert("standard".into(), json!(rec.standard));
            params.insert("dn".into(), json!(rec.dn_mm));
            params.insert("outer_dia_mm".into(), json!(rec.outer_dia_mm));
            params.insert("total_height_mm".into(), json!(rec.total_height_mm));
            params.insert("mass_kg".into(), json!(rec.unit_weight_kg));
            (cname, bname, format!("{} DN{} Ø{:.0}×H{:.0}", rec.standard, rec.dn_mm, rec.outer_dia_mm, rec.total_height_mm))
        }
        "platform" => {
            if is_head {
                return Err(invalid("parent_id", "操作平台仅支持安装在筒节（shell）上"));
            }
            let width = input.platform_width_mm.unwrap_or(800.0);
            if !(600.0..=1500.0).contains(&width) {
                return Err(invalid("platform_width_mm", "GB 4053.3 平台宽度需在 600 ~ 1500 mm 之间"));
            }
            let arc_deg = input.platform_arc_deg.unwrap_or(180.0);
            if !(45.0..=360.0).contains(&arc_deg) {
                return Err(invalid("platform_arc_deg", "平台包角需在 45° ~ 360° 之间"));
            }
            let gap = input.standoff_mm.unwrap_or(50.0).clamp(20.0, 200.0);
            let r_in = r_out + gap;
            let r_ext = r_in + width;
            let deck_t = 6.0;
            let rail_h = 1050.0;
            let arc_rad = arc_deg.to_radians();
            let full_ring = arc_deg >= 355.0;
            control::progress(0.2, &format!("创建操作平台 {id}：GB 4053.3 W={width:.0} {arc_deg:.0}°"));
            let (comp_id, cname, bname) = create_component(&format!("PLATFORM_W{width:.0}_{arc_deg:.0}D"))?;

            let a_start = input.angle_deg - arc_deg * 0.5;
            let yz_at = |ang: f64, r: f64| {
                let dr = radial_dir(ang);
                [dr[1] * r, dr[2] * r]
            };
            let pt3_at = |x: f64, ang: f64, r: f64| {
                let dr = radial_dir(ang);
                [x, dr[1] * r, dr[2] * r]
            };

            // 1. 平台花纹钢板/格栅踏板
            if full_ring {
                cmd("solid.cylinder", json!({
                    "radius": r_ext,
                    "height": deck_t,
                    "base": [x_abs, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": bname,
                }))?;
                cmd("solid.cylinder", json!({
                    "radius": r_in,
                    "height": deck_t + 20.0,
                    "base": [x_abs - 10.0, 0.0, 0.0],
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "cut",
                    "targets": [bname],
                }))?;
            } else {
                let segs = ((arc_deg / 15.0).ceil() as usize).clamp(4, 24);
                let mut pts = Vec::with_capacity((segs + 1) * 2);
                for i in 0..=segs {
                    let ang = a_start + arc_deg * (i as f64) / (segs as f64);
                    pts.push(yz_at(ang, r_ext));
                }
                for i in (0..=segs).rev() {
                    let ang = a_start + arc_deg * (i as f64) / (segs as f64);
                    pts.push(yz_at(ang, r_in));
                }
                let sk = format!("Sk_PlatDeck_{comp_id}");
                cmd("sketch.create", json!({ "plane": "YZ", "name": sk }))?;
                cmd("sketch.line", json!({ "points": pts, "closed": true }))?;
                let mut ex = json!({
                    "sketch": sk,
                    "distance": deck_t,
                    "direction": "positive",
                    "operation": "new",
                    "body_name": bname,
                });
                if x_abs.abs() > 1e-9 {
                    ex["start_offset"] = json!(x_abs);
                }
                cmd("solid.extrude", ex)?;
            }

            let arc_len_out = r_ext * arc_rad;
            let n_spans = (arc_len_out / 1000.0).ceil().clamp(2.0, 16.0) as usize;
            let n_brackets = (arc_len_out / 1200.0).ceil().clamp(2.0, 8.0) as usize;

            if !preview {
                let mut tools: Vec<String> = Vec::new();
                let post_r = r_ext - 20.0;
                let post_count = if full_ring { n_spans } else { n_spans + 1 };
                let mut post_angles = Vec::with_capacity(post_count);
                for i in 0..post_count {
                    let ang = a_start + arc_deg * (i as f64) / (n_spans as f64);
                    post_angles.push(ang);
                    let pb = format!("{bname}_p{i}");
                    cmd("solid.cylinder", json!({
                        "radius": 19.0,
                        "height": rail_h,
                        "base": pt3_at(x_abs + deck_t - 1.0, ang, post_r),
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "new",
                        "body_name": pb,
                    }))?;
                    tools.push(pb);
                }

                // 2. 顶部扶手（H=1050）与中间横杆（H=525）
                for i in 0..n_spans {
                    let a0 = post_angles[i];
                    let a1 = if full_ring { post_angles[(i + 1) % post_count] } else { post_angles[i + 1] };
                    for &(h_off, rad, tag) in &[(rail_h, 16.0, "tr"), (525.0, 12.5, "mr")] {
                        let p0 = pt3_at(x_abs + deck_t + h_off, a0, post_r);
                        let p1 = pt3_at(x_abs + deck_t + h_off, a1, post_r);
                        let dv = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
                        let seg_l = (dv[0] * dv[0] + dv[1] * dv[1] + dv[2] * dv[2]).sqrt();
                        if seg_l > 1.0 {
                            let rb = format!("{bname}_{tag}{i}");
                            cmd("solid.cylinder", json!({
                                "radius": rad,
                                "height": seg_l,
                                "base": p0,
                                "axis": [dv[0] / seg_l, dv[1] / seg_l, dv[2] / seg_l],
                                "operation": "new",
                                "body_name": rb,
                            }))?;
                            tools.push(rb);
                        }
                    }
                }

                // 3. 踢脚板（H=100 mm，沿外缘）
                let kick_b = format!("{bname}_kick");
                if full_ring {
                    cmd("solid.cylinder", json!({
                        "radius": r_ext,
                        "height": 100.0,
                        "base": [x_abs + deck_t - 1.0, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "new",
                        "body_name": kick_b,
                    }))?;
                    cmd("solid.cylinder", json!({
                        "radius": r_ext - 6.0,
                        "height": 120.0,
                        "base": [x_abs + deck_t - 10.0, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [kick_b],
                    }))?;
                } else {
                    let segs = ((arc_deg / 15.0).ceil() as usize).clamp(4, 24);
                    let mut kpts = Vec::with_capacity((segs + 1) * 2);
                    for i in 0..=segs {
                        let ang = a_start + arc_deg * (i as f64) / (segs as f64);
                        kpts.push(yz_at(ang, r_ext));
                    }
                    for i in (0..=segs).rev() {
                        let ang = a_start + arc_deg * (i as f64) / (segs as f64);
                        kpts.push(yz_at(ang, r_ext - 6.0));
                    }
                    let sk_k = format!("Sk_PlatKick_{comp_id}");
                    cmd("sketch.create", json!({ "plane": "YZ", "name": sk_k }))?;
                    cmd("sketch.line", json!({ "points": kpts, "closed": true }))?;
                    let mut ex_k = json!({
                        "sketch": sk_k,
                        "distance": 100.0,
                        "direction": "positive",
                        "operation": "new",
                        "body_name": kick_b,
                    });
                    if (x_abs + deck_t - 1.0).abs() > 1e-9 {
                        ex_k["start_offset"] = json!(x_abs + deck_t - 1.0);
                    }
                    cmd("solid.extrude", ex_k)?;
                }
                tools.push(kick_b);

                // 4. 平台下部径向支撑牛腿
                for i in 0..n_brackets {
                    let ang = if full_ring {
                        a_start + 360.0 * (i as f64) / (n_brackets as f64)
                    } else if n_brackets == 1 {
                        input.angle_deg
                    } else {
                        a_start + arc_deg * (i as f64) / ((n_brackets - 1) as f64)
                    };
                    let norm_ang = ang.rem_euclid(360.0);
                    let bb = format!("{bname}_brk{i}");
                    extrude_radial_plate(
                        &format!("Sk_PlatBrk_{comp_id}_{i}"),
                        r_out - 2.0,
                        r_ext - 40.0,
                        6.0,
                        norm_ang,
                        x_abs - 300.0,
                        302.0,
                        "new",
                        &bb,
                    )?;
                    tools.push(bb);
                }

                cmd("solid.combine", json!({
                    "target": bname,
                    "tools": tools,
                    "operation": "join",
                    "touching": "one_body",
                    "keep_tools": false,
                }))?;
            }

            let area_m2 = 0.5 * (r_ext * r_ext - r_in * r_in) * arc_rad * 1e-6;
            let mass_kg = area_m2 * 58.0 + (arc_len_out * 1e-3) * 18.0 + (n_brackets as f64) * 12.0;
            params.insert("standard".into(), json!("GB 4053.3-2009"));
            params.insert("platform_width_mm".into(), json!(width));
            params.insert("platform_arc_deg".into(), json!(arc_deg));
            params.insert("platform_area_m2".into(), json!((area_m2 * 100.0).round() / 100.0));
            params.insert("rail_height_mm".into(), json!(rail_h));
            params.insert("bracket_count".into(), json!(n_brackets));
            params.insert("mass_kg".into(), json!((mass_kg * 10.0).round() / 10.0));
            (cname, bname, format!("GB 4053.3 W={width:.0} {arc_deg:.0}° ({area_m2:.2}m²)"))
        }
        "ladder" => {
            if is_head {
                return Err(invalid("parent_id", "钢直梯仅支持安装在筒节（shell）上"));
            }
            let len = input.ladder_length_mm.unwrap_or(3600.0);
            if !(600.0..=15000.0).contains(&len) {
                return Err(invalid("ladder_length_mm", "GB 4053.1 钢直梯高度需在 600 ~ 15000 mm 之间"));
            }
            let standoff = input.standoff_mm.unwrap_or(200.0).clamp(150.0, 400.0);
            let with_cage = input.with_cage.unwrap_or(len > 3000.0);
            let half_w = 225.0; // GB 4053.1 梯宽 450 mm
            let rung_pitch = 300.0;
            let rung_count = (len / rung_pitch).floor().max(2.0) as usize;
            let r_lad = r_out + standoff;
            let tang = [0.0, d[2], -d[1]];
            let pt_rt = |x: f64, r: f64, s: f64| [
                x,
                d[1] * r + tang[1] * s,
                d[2] * r + tang[2] * s,
            ];
            control::progress(0.2, &format!("创建钢直梯 {id}：GB 4053.1 L={len:.0}"));
            let (_cid, cname, bname) = create_component(&format!("LADDER_L{len:.0}"))?;

            // 1. 左梯梁
            cmd("solid.cylinder", json!({
                "radius": 18.0,
                "height": len,
                "base": pt_rt(x_abs, r_lad, -half_w),
                "axis": [1.0, 0.0, 0.0],
                "operation": "new",
                "body_name": bname,
            }))?;

            if !preview {
                let mut tools: Vec<String> = Vec::new();
                // 右梯梁
                let rrail = format!("{bname}_rr");
                cmd("solid.cylinder", json!({
                    "radius": 18.0,
                    "height": len,
                    "base": pt_rt(x_abs, r_lad, half_w),
                    "axis": [1.0, 0.0, 0.0],
                    "operation": "new",
                    "body_name": rrail,
                }))?;
                tools.push(rrail);

                // 2. Ø20 踏棍（300 mm 步距，几何渲染上限 24 根）
                let render_rungs = rung_count.min(24);
                for i in 0..render_rungs {
                    let xr = x_abs + (i as f64 + 0.5) * len / (render_rungs as f64);
                    let rb = format!("{bname}_rg{i}");
                    cmd("solid.cylinder", json!({
                        "radius": 10.0,
                        "height": half_w * 2.0,
                        "base": pt_rt(xr, r_lad, -half_w),
                        "axis": tang,
                        "operation": "new",
                        "body_name": rb,
                    }))?;
                    tools.push(rb);
                }

                // 3. 撑脚拉杆（每 1500 mm 一对，首尾必设）
                let n_ties = ((len / 1500.0).ceil() as usize + 1).clamp(2, 10);
                for i in 0..n_ties {
                    let xt = x_abs + len * (i as f64) / ((n_ties - 1) as f64);
                    for &(side, stag) in &[(-half_w, "l"), (half_w, "r")] {
                        let tb = format!("{bname}_tie{i}{stag}");
                        cmd("solid.cylinder", json!({
                            "radius": 12.0,
                            "height": standoff + 4.0,
                            "base": pt_rt(xt, r_out - 2.0, side),
                            "axis": d,
                            "operation": "new",
                            "body_name": tb,
                        }))?;
                        tools.push(tb);
                    }
                }

                // 4. GB 4053.1 Ø700 安全护笼（自 2100 mm 起至梯顶 +1050 mm）
                if with_cage && len > 2100.0 {
                    let x_c0 = x_abs + 2100.0;
                    let x_c1 = x_abs + len + 1050.0;
                    let cage_h = (x_c1 - x_c0).max(600.0);
                    let r_cage = 350.0;
                    let r_center = r_lad + r_cage;
                    let hoop_angles: [f64; 7] = [-90.0, -60.0, -30.0, 0.0, 30.0, 60.0, 90.0];
                    let cage_pt = |x: f64, deg: f64| {
                        let rad = deg.to_radians();
                        pt_rt(x, r_center + r_cage * rad.cos(), r_cage * rad.sin())
                    };
                    // 5 根立杆（沿外半圆均布）
                    for (idx, &deg) in [-60.0, -30.0, 0.0, 30.0, 60.0].iter().enumerate() {
                        let vb = format!("{bname}_cv{idx}");
                        cmd("solid.cylinder", json!({
                            "radius": 10.0,
                            "height": cage_h,
                            "base": cage_pt(x_c0, deg),
                            "axis": [1.0, 0.0, 0.0],
                            "operation": "new",
                            "body_name": vb,
                        }))?;
                        tools.push(vb);
                    }
                    // 水平护笼圈（每 1200 mm 一道，上限 8 道）
                    let n_hoops = ((cage_h / 1200.0).ceil() as usize + 1).clamp(2, 8);
                    for h in 0..n_hoops {
                        let xh = x_c0 + cage_h * (h as f64) / ((n_hoops - 1) as f64);
                        for s in 0..(hoop_angles.len() - 1) {
                            let p0 = cage_pt(xh, hoop_angles[s]);
                            let p1 = cage_pt(xh, hoop_angles[s + 1]);
                            let dv = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
                            let seg_l = (dv[0] * dv[0] + dv[1] * dv[1] + dv[2] * dv[2]).sqrt();
                            if seg_l > 1.0 {
                                let hb = format!("{bname}_ch{h}_{s}");
                                cmd("solid.cylinder", json!({
                                    "radius": 10.0,
                                    "height": seg_l,
                                    "base": p0,
                                    "axis": [dv[0] / seg_l, dv[1] / seg_l, dv[2] / seg_l],
                                    "operation": "new",
                                    "body_name": hb,
                                }))?;
                                tools.push(hb);
                            }
                        }
                    }
                }

                cmd("solid.combine", json!({
                    "target": bname,
                    "tools": tools,
                    "operation": "join",
                    "touching": "one_body",
                    "keep_tools": false,
                }))?;
            }

            let cage_len_m = if with_cage && len > 2100.0 {
                (len + 1050.0 - 2100.0).max(0.0) * 1e-3
            } else {
                0.0
            };
            let mass_kg = (len * 1e-3) * 16.0 + cage_len_m * 22.0;
            params.insert("standard".into(), json!("GB 4053.1-2009"));
            params.insert("ladder_length_mm".into(), json!(len));
            params.insert("ladder_width_mm".into(), json!(450.0));
            params.insert("standoff_mm".into(), json!(standoff));
            params.insert("rung_count".into(), json!(rung_count));
            params.insert("with_cage".into(), json!(with_cage));
            params.insert("mass_kg".into(), json!((mass_kg * 10.0).round() / 10.0));
            let cage_tag = if with_cage { " (含Ø700护笼)" } else { "" };
            (cname, bname, format!("GB 4053.1 L={len:.0}mm{cage_tag}"))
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
