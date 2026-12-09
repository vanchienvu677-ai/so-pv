//! 通用必配标准附件 —— `insert-accessory`：
//! 1. 吊耳（`lifting_lug`，HG/T 21574-2018 SP 板式 / TPB 顶板式，带吊孔与垫板）
//! 2. 铭牌及支架（`nameplate`，140×100 mm 铭牌 + 保温支架）
//! 3. 接地板（`earthing_lug`，50×50×8 mm 不锈钢接地耳板）

use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::geometry::{create_component, cut_bolt_circle_pattern, radial_dir};
use crate::parent_resolve::{head_outer_surface_x, resolve_axial_x, resolve_parent};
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
    is_tailing: Option<bool>,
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
    tag: &str,
    center: [f64; 3],
    axis: [f64; 3],
    u_vec: [f64; 3],
    v_vec: [f64; 3],
    bolt_circle_r: f64,
    hole_r: f64,
    count: usize,
    cut_height: f64,
) -> Result<(), PluginError> {
    cut_bolt_circle_pattern(
        body,
        &format!("{body}_{tag}"),
        center,
        axis,
        u_vec,
        v_vec,
        bolt_circle_r,
        hole_r,
        -4.0,
        cut_height + 8.0,
        count.max(4) as u32,
        true,
    )
}

/// 在法兰密封面侧叠加金属缠绕垫片环（HG/T 20610-2009）+ 均布全螺纹螺柱与双螺母阵列（HG/T 20613-2009，仅约 6 次调用）。
#[allow(clippy::too_many_arguments)]
fn add_flange_fasteners_and_gasket(
    body: &str,
    tag: &str,
    flange_base: [f64; 3],
    axis: [f64; 3],
    u_vec: [f64; 3],
    v_vec: [f64; 3],
    gasket_r_out: f64,
    gasket_r_in: f64,
    bolt_circle_r: f64,
    hole_r: f64,
    count: usize,
    flange_thk: f64,
) -> Result<(), PluginError> {
    let n = count.max(4);
    let gsk_thk = 3.0;
    let gsk_b = format!("{body}_{tag}_gsk");
    let pt = |off: f64| {
        [
            flange_base[0] + axis[0] * off,
            flange_base[1] + axis[1] * off,
            flange_base[2] + axis[2] * off,
        ]
    };
    cmd(
        "solid.cylinder",
        json!({
            "radius": gasket_r_out,
            "height": gsk_thk,
            "base": pt(-gsk_thk),
            "axis": axis,
            "operation": "new",
            "body_name": gsk_b,
        }),
    )?;
    cmd(
        "solid.cylinder",
        json!({
            "radius": gasket_r_in.max(4.0),
            "height": gsk_thk + 6.0,
            "base": pt(-gsk_thk - 3.0),
            "axis": axis,
            "operation": "cut",
            "targets": [gsk_b],
        }),
    )?;
    let bolt_r = (hole_r - 1.0).max(5.0);
    let nut_r = bolt_r * 1.6;
    let nut_h = (bolt_r * 1.5).clamp(8.0, 22.0);
    let stud_len = flange_thk + gsk_thk + 2.0 * nut_h + 10.0;
    let th0 = std::f64::consts::PI / (n as f64);
    let (cy, cz) = (th0.cos(), th0.sin());
    let bpt = |off: f64| {
        let p = pt(off);
        [
            p[0] + u_vec[0] * bolt_circle_r * cy + v_vec[0] * bolt_circle_r * cz,
            p[1] + u_vec[1] * bolt_circle_r * cy + v_vec[1] * bolt_circle_r * cz,
            p[2] + u_vec[2] * bolt_circle_r * cy + v_vec[2] * bolt_circle_r * cz,
        ]
    };
    let seed = format!("{body}_{tag}_st0");
    cmd(
        "solid.cylinder",
        json!({
            "radius": bolt_r,
            "height": stud_len,
            "base": bpt(-gsk_thk - nut_h - 5.0),
            "axis": axis,
            "operation": "new",
            "body_name": seed,
        }),
    )?;
    cmd(
        "solid.cylinder",
        json!({
            "radius": nut_r,
            "height": nut_h,
            "base": bpt(-gsk_thk - nut_h),
            "axis": axis,
            "operation": "join",
            "targets": [seed],
        }),
    )?;
    cmd(
        "solid.cylinder",
        json!({
            "radius": nut_r,
            "height": nut_h,
            "base": bpt(flange_thk),
            "axis": axis,
            "operation": "join",
            "targets": [seed],
        }),
    )?;
    let mut tools = vec![gsk_b, seed.clone()];
    if n > 1 {
        if let Ok(pat) = cmd(
            "solid.pattern.circular",
            json!({
                "bodies": [seed],
                "axis": { "origin": flange_base, "dir": axis },
                "count": n,
                "angle": "360 deg",
                "body_name_template": format!("{body}_{tag}_st{{i}}"),
                "body_name_start": 1,
            }),
        ) {
            if let Some(arr) = pat.get("created_bodies").and_then(|v| v.as_array()) {
                for v in arr {
                    if let Some(s) = v.as_str() {
                        tools.push(s.to_string());
                    }
                }
            }
        }
    }
    let _ = cmd(
        "solid.combine",
        json!({
            "target": body,
            "tools": tools,
            "operation": "join",
            "touching": "one_body",
            "keep_tools": false,
        }),
    );
    Ok(())
}

/// 按 SP 板式吊耳标准轮廓拉伸：底部窄、孔心处宽、顶部以孔心为圆心做半圆。
fn extrude_radial_lug_profile(
    sk_name: &str,
    r_base: f64,
    r_hole: f64,
    top_half: f64,
    bottom_half: f64,
    angle_deg: f64,
    x_start: f64,
    x_len: f64,
    body: &str,
) -> Result<(), PluginError> {
    let d = radial_dir(angle_deg);
    let t = [0.0, d[2], -d[1]];
    let pt = |r: f64, s: f64| [d[1] * r + t[1] * s, d[2] * r + t[2] * s];
    let bl = pt(r_base, -bottom_half);
    let tl = pt(r_hole, -top_half);
    let tr = pt(r_hole, top_half);
    let br = pt(r_base, bottom_half);
    cmd("sketch.create", json!({ "plane": "YZ", "name": sk_name }))?;
    cmd("sketch.line", json!({ "points": [bl, tl] }))?;
    cmd(
        "sketch.arc.center_point",
        json!({
            "center": pt(r_hole, 0.0),
            "start": tl,
            "end": tr,
        }),
    )?;
    cmd("sketch.line", json!({ "points": [tr, br] }))?;
    cmd("sketch.line", json!({ "points": [br, bl] }))?;
    let mut args = json!({
        "sketch": sk_name,
        "distance": x_len,
        "direction": "positive",
        "operation": "new",
        "body_name": body,
    });
    if x_start.abs() > 1e-9 {
        args["start_offset"] = json!(x_start);
    }
    cmd("solid.extrude", args)?;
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

/// 吊耳三角加强筋：底部宽、顶部窄，沿 X 向拉伸成板，贴在耳板两侧。
fn extrude_radial_gusset(
    sk_name: &str,
    r_base: f64,
    r_top: f64,
    half_base: f64,
    half_top: f64,
    angle_deg: f64,
    x_start: f64,
    x_len: f64,
    body: &str,
) -> Result<(), PluginError> {
    let d = radial_dir(angle_deg);
    let t = [0.0, d[2], -d[1]];
    let pt = |r: f64, s: f64| [d[1] * r + t[1] * s, d[2] * r + t[2] * s];
    let pts = vec![
        pt(r_base, -half_base),
        pt(r_top, -half_top),
        pt(r_top, half_top),
        pt(r_base, half_base),
    ];
    cmd("sketch.create", json!({ "plane": "YZ", "name": sk_name }))?;
    cmd("sketch.line", json!({ "points": pts, "closed": true }))?;
    cmd(
        "solid.extrude",
        json!({
            "sketch": sk_name,
            "distance": x_len,
            "start_offset": x_start,
            "direction": "positive",
            "operation": "join",
            "targets": [body],
        }),
    )?;
    Ok(())
}

/// 弧形贴壁垫板：内外两条同心圆弧加两条径向边，沿 X 向拉伸成随筒体曲率的垫板。
fn extrude_curved_pad(
    sk_name: &str,
    r_in: f64,
    r_out: f64,
    half_tangential: f64,
    angle_deg: f64,
    x_start: f64,
    x_len: f64,
    body: &str,
) -> Result<(), PluginError> {
    let half_ang = (half_tangential / r_out.max(1e-6))
        .asin()
        .clamp(0.001, 1.45);
    let a0 = angle_deg.to_radians() - half_ang;
    let a1 = angle_deg.to_radians() + half_ang;
    let pt = |r: f64, a: f64| [r * a.cos(), r * a.sin()];
    let i0 = pt(r_in, a0);
    let o0 = pt(r_out, a0);
    let o1 = pt(r_out, a1);
    let i1 = pt(r_in, a1);
    cmd("sketch.create", json!({ "plane": "YZ", "name": sk_name }))?;
    cmd("sketch.line", json!({ "points": [i0, o0] }))?;
    cmd(
        "sketch.arc.center_point",
        json!({ "center": [0.0, 0.0], "start": o0, "end": o1 }),
    )?;
    cmd("sketch.line", json!({ "points": [o1, i1] }))?;
    // 内外弧都按逆时针短弧绘制；内弧反向闭合，避免被解释为近整圆。
    cmd(
        "sketch.arc.center_point",
        json!({ "center": [0.0, 0.0], "start": i0, "end": i1 }),
    )?;
    cmd(
        "solid.extrude",
        json!({
            "sketch": sk_name,
            "distance": x_len,
            "start_offset": x_start,
            "direction": "positive",
            "operation": "join",
            "targets": [body],
        }),
    )?;
    Ok(())
}

/// TPB 顶部板式吊耳（封头）：水平顶板贴在封头顶点，立板沿轴线伸出，销孔沿 Z 向贯穿。
fn create_tpb_head_lug(
    comp_id: u64,
    bname: &str,
    x_surf: f64,
    sign: f64,
    dims: &catalog::LiftingLugDims,
    preview: bool,
) -> Result<(), PluginError> {
    let pad_w = dims.pad_width_mm.max(dims.width_mm);
    let pad_h = dims.pad_height_mm.max(dims.width_mm);
    let pad_b = format!("{bname}_pad");
    let x_pad = if sign >= 0.0 {
        x_surf
    } else {
        x_surf - dims.pad_thk_mm
    };
    // 顶部水平垫板：YZ 平面矩形，沿封头轴线方向贴住顶点。
    cmd(
        "sketch.create",
        json!({ "plane": "YZ", "name": format!("Sk_TpbPad_{comp_id}") }),
    )?;
    cmd(
        "sketch.line",
        json!({
            "points": [
                [-pad_w / 2.0, -pad_h / 2.0],
                [pad_w / 2.0, -pad_h / 2.0],
                [pad_w / 2.0, pad_h / 2.0],
                [-pad_w / 2.0, pad_h / 2.0],
            ],
            "closed": true,
        }),
    )?;
    cmd(
        "solid.extrude",
        json!({
            "sketch": format!("Sk_TpbPad_{comp_id}"),
            "distance": dims.pad_thk_mm,
            "start_offset": x_pad,
            "direction": "positive",
            "operation": "new",
            "body_name": pad_b,
        }),
    )?;

    // 立板：XY 平面内按“底宽—孔心宽—顶部半圆”轮廓，沿 Z 向拉伸厚度。
    let x_h = x_surf + sign * dims.hole_center_mm;
    let half_w = dims.width_mm / 2.0;
    let bottom_half = dims.bottom_width_mm / 2.0;
    let bl = [x_surf, -bottom_half];
    let tl = [x_h, -half_w];
    let tr = [x_h, half_w];
    let br = [x_surf, bottom_half];
    cmd(
        "sketch.create",
        json!({ "plane": "XY", "name": format!("Sk_TpbLug_{comp_id}") }),
    )?;
    cmd("sketch.line", json!({ "points": [bl, tl] }))?;
    cmd(
        "sketch.arc.center_point",
        json!({ "center": [x_h, 0.0], "start": tl, "end": tr }),
    )?;
    cmd("sketch.line", json!({ "points": [tr, br] }))?;
    cmd("sketch.line", json!({ "points": [br, bl] }))?;
    cmd(
        "solid.extrude",
        json!({
            "sketch": format!("Sk_TpbLug_{comp_id}"),
            "distance": dims.thickness_mm,
            "start_offset": -dims.thickness_mm / 2.0,
            "direction": "positive",
            "operation": "new",
            "body_name": bname,
        }),
    )?;
    cmd(
        "solid.combine",
        json!({
            "target": bname,
            "tools": [pad_b],
            "operation": "join",
            "keep_tools": false,
        }),
    )?;

    if !preview {
        let gusset_t = (dims.thickness_mm * 0.65).clamp(6.0, 24.0);
        let gusset_h = (dims.height_mm * 0.48).max(40.0);
        let gusset_base = dims.width_mm * 0.38;
        for (gi, sgn) in [-1.0_f64, 1.0_f64].iter().enumerate() {
            let z_center = sgn * (dims.thickness_mm / 2.0 + gusset_t / 2.0);
            let sk = format!("Sk_TpbGusset_{comp_id}_{gi}");
            cmd("sketch.create", json!({ "plane": "XY", "name": sk }))?;
            cmd(
                "sketch.line",
                json!({
                    "points": [
                        [x_surf, -gusset_base / 2.0],
                        [x_surf, gusset_base / 2.0],
                        [x_surf + sign * gusset_h, 0.0],
                    ],
                    "closed": true,
                }),
            )?;
            cmd(
                "solid.extrude",
                json!({
                    "sketch": sk,
                    "distance": gusset_t,
                    "start_offset": z_center - gusset_t / 2.0,
                    "direction": "positive",
                    "operation": "join",
                    "targets": [bname],
                }),
            )?;
        }
        // 销孔沿 Z 向贯穿立板。
        cmd(
            "solid.cylinder",
            json!({
                "radius": dims.hole_dia_mm / 2.0,
                "height": dims.thickness_mm + 20.0,
                "base": [x_h, 0.0, -dims.thickness_mm / 2.0 - 10.0],
                "axis": [0.0, 0.0, 1.0],
                "operation": "cut",
                "targets": [bname],
            }),
        )?;
    }
    Ok(())
}

pub fn insert(raw: &Value) -> Result<Value, PluginError> {
    let input: AccessoryInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;

    let atype = input.accessory_type.trim().to_ascii_lowercase();
    if !matches!(
        atype.as_str(),
        "lifting_lug"
            | "nameplate"
            | "earthing_lug"
            | "sight_glass"
            | "level_gauge"
            | "safety_valve"
            | "breather_valve"
            | "flame_arrestor"
            | "platform"
            | "ladder"
    ) {
        return Err(invalid(
            "accessory_type",
            "附件类型仅支持 lifting_lug / nameplate / earthing_lug / sight_glass / level_gauge / safety_valve / breather_valve / flame_arrestor / platform / ladder",
        ));
    }
    if !(0.0..360.0).contains(&input.angle_deg) {
        return Err(invalid("angle_deg", "方位角需在 0° ~ 360° 之间"));
    }

    let lug_style_early = input
        .lug_style
        .as_deref()
        .unwrap_or("SP")
        .trim()
        .to_ascii_uppercase();
    let mut doc = store::open(input.if_revision)?;
    let (parent, _) = resolve_parent(
        &doc,
        &input.parent_id,
        &[
            "shell",
            "elliptical_head",
            "spherical_head",
            "dished_head",
            "flat_head",
        ],
        "通用附件支持挂在筒节（shell）或封头（elliptical/spherical/dished/flat）上",
    )?;
    let di = parent.di_mm;
    let t_shell = parent.thickness_mm;
    let axial_ref = input.axial_ref.as_deref().unwrap_or("left_tl").to_string();
    let is_head = parent.kind != "shell";
    let (axial_pos, x_abs, r_out, d, mount_base) = if is_head {
        let sign = if parent.direction.eq_ignore_ascii_case("-X") {
            -1.0
        } else {
            1.0
        };
        let x_surf = head_outer_surface_x(&parent, 0.0);
        let r_out = di / 2.0 + t_shell;
        // SP/HP 是侧壁板式吊耳，封头上只能落在直边段；TPB/AX 及封头中心附件走顶点。
        let side_lug =
            atype == "lifting_lug" && (lug_style_early == "SP" || lug_style_early == "HP");
        if side_lug {
            let h2 = parent.straight_flange_mm.unwrap_or(0.0);
            if h2 < 1.0 {
                return Err(invalid(
                    "parent_id",
                    "该封头直边高度为 0，SP/HP 侧壁吊耳无处贴壁；请挂筒节或改用 TPB",
                ));
            }
            let tangent_x = if sign < 0.0 {
                parent.slot.end_mm()
            } else {
                parent.slot.start_mm
            };
            let x_side = tangent_x + sign * (h2 * 0.5);
            let side_dir = radial_dir(input.angle_deg);
            (
                0.0,
                x_side,
                r_out,
                side_dir,
                [x_side, side_dir[1] * r_out, side_dir[2] * r_out],
            )
        } else {
            (0.0, x_surf, r_out, [sign, 0.0, 0.0], [x_surf, 0.0, 0.0])
        }
    } else {
        let pos = input.axial_pos_mm.unwrap_or(parent.slot.length_mm * 0.5);
        let x = resolve_axial_x(&parent.slot, &axial_ref, pos, "父筒节")?;
        let r = di / 2.0 + t_shell;
        let dir = radial_dir(input.angle_deg);
        (pos, x, r, dir, [x, dir[1] * r, dir[2] * r])
    };
    let ref_v = if d[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u_raw = [
        d[1] * ref_v[2] - d[2] * ref_v[1],
        d[2] * ref_v[0] - d[0] * ref_v[2],
        d[0] * ref_v[1] - d[1] * ref_v[0],
    ];
    let ul = (u_raw[0] * u_raw[0] + u_raw[1] * u_raw[1] + u_raw[2] * u_raw[2])
        .sqrt()
        .max(1e-9);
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
            let style = lug_style_early.clone();
            let is_tailing = input.is_tailing.unwrap_or(false);
            let role_cn = if is_tailing { "溜尾吊耳" } else { "主吊耳" };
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
                params.insert("is_tailing".into(), json!(is_tailing));
                params.insert("lug_role".into(), json!(role_cn));
                params.insert("load_ton".into(), json!(load_t));
                params.insert("pipe_od_mm".into(), json!(ax.pipe_od_mm));
                params.insert("length_l_mm".into(), json!(ax.length_l_mm));
                params.insert("standard".into(), json!("HG/T 21574-2018"));
                (
                    cname,
                    bname,
                    format!(
                        "{role_cn} AX-{load_t:.1}t Ø{:.0}×L{:.0}",
                        ax.pipe_od_mm, ax.length_l_mm
                    ),
                )
            } else {
                let dims = catalog::lifting_lug_dims_for(&style, load_t);
                control::progress(0.2, &format!("创建吊耳 {id}：{style}-{load_t:.1}t"));
                let (comp_id, cname, bname) =
                    create_component(&format!("LUG_{style}_{load_t:.0}T"))?;

                // 耳板主体：SP/HP/TPB 均按 HG/T 21574 的底宽、孔心宽、顶部半圆轮廓拉伸。
                // HP/TPB 再叠加各自的垫板、顶板和三角加强筋，不再用矩形平板代替。
                if is_head && style == "TPB" {
                    let sign = if parent.direction.eq_ignore_ascii_case("-X") {
                        -1.0
                    } else {
                        1.0
                    };
                    create_tpb_head_lug(comp_id, &bname, x_abs, sign, &dims, preview)?;
                } else if style == "SP" || style == "HP" || style == "TPB" {
                    extrude_radial_lug_profile(
                        &format!("Sk_Lug_{comp_id}"),
                        r_out + dims.pad_thk_mm - 1.0,
                        r_out + dims.hole_center_mm,
                        dims.width_mm / 2.0,
                        dims.bottom_width_mm / 2.0,
                        input.angle_deg,
                        x_abs - dims.thickness_mm / 2.0,
                        dims.thickness_mm,
                        &bname,
                    )?;
                } else {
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
                }

                if !preview && !(is_head && style == "TPB") {
                    // SP：圆形贴壁垫板；HP：弧形贴壁垫板；TPB：顶部水平垫板。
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
                    } else if style == "HP" {
                        // HP 卧式设备板式吊耳：弧形贴壁垫板，沿筒体轴向展开并贴合外圆。
                        extrude_curved_pad(
                            &format!("Sk_LugPad_{comp_id}"),
                            r_out - 1.5,
                            r_out + dims.pad_thk_mm,
                            dims.pad_width_mm / 2.0,
                            input.angle_deg,
                            x_abs - dims.pad_height_mm / 2.0,
                            dims.pad_height_mm,
                            &bname,
                        )?;
                    } else {
                        // SP 板式吊耳：圆形贴壁垫板，直径取标准 D1，厚度取 S1。
                        let pad_b = format!("{bname}_pad");
                        let pad_base = [x_abs, d[1] * (r_out - 2.0), d[2] * (r_out - 2.0)];
                        cmd(
                            "solid.cylinder",
                            json!({
                                "radius": dims.pad_dia_mm / 2.0,
                                "height": dims.pad_thk_mm + 2.0,
                                "base": pad_base,
                                "axis": d,
                                "operation": "new",
                                "body_name": pad_b,
                            }),
                        )?;
                        cmd(
                            "solid.combine",
                            json!({
                                "target": bname,
                                "tools": [pad_b],
                                "operation": "join",
                                "keep_tools": false,
                            }),
                        )?;
                    }
                    // HP/TPB 的三角加强筋：两侧各一块，连接耳板与垫板/顶板。
                    if style == "HP" || style == "TPB" {
                        let gusset_t = (dims.thickness_mm * 0.65).clamp(6.0, 24.0);
                        let gusset_h = (dims.height_mm * 0.52).max(40.0);
                        for (gi, sgn) in [-1.0_f64, 1.0_f64].iter().enumerate() {
                            let gx = x_abs + sgn * (dims.thickness_mm * 0.5 + gusset_t * 0.5);
                            extrude_radial_gusset(
                                &format!("Sk_LugGusset_{comp_id}_{gi}"),
                                r_out - 1.0,
                                r_out + gusset_h,
                                dims.thickness_mm * 1.05,
                                dims.thickness_mm * 0.35,
                                input.angle_deg,
                                gx - gusset_t / 2.0,
                                gusset_t,
                                &bname,
                            )?;
                        }
                    }
                    // 切吊装销孔：孔轴沿耳板厚度方向（X 向），贯穿整块耳板。
                    let r_hole = r_out + dims.hole_center_mm;
                    let hole_base = [
                        x_abs - dims.thickness_mm / 2.0 - 10.0,
                        d[1] * r_hole,
                        d[2] * r_hole,
                    ];
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": dims.hole_dia_mm / 2.0,
                            "height": dims.thickness_mm + 20.0,
                            "base": hole_base,
                            "axis": [1.0, 0.0, 0.0],
                            "operation": "cut",
                            "targets": [bname],
                        }),
                    )?;
                }
                params.insert("lug_style".into(), json!(style));
                params.insert("is_tailing".into(), json!(is_tailing));
                params.insert("lug_role".into(), json!(role_cn));
                params.insert("load_ton".into(), json!(load_t));
                params.insert("standard".into(), json!("HG/T 21574-2018"));
                (cname, bname, format!("{role_cn} {style}-{load_t:.1}t"))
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
                // 凸起边框 + 四角铆钉（TSG 21-2016 / NB/T 47015-2023，单张 DXF 一次挤出，3 次调用）
                let tang = [0.0, d[2], -d[1]];
                let mut np_dxf = String::new();
                // 4 条边框条（宽 5 mm）
                for &(x0, y0, x1, y1) in &[
                    (-68.0_f64, -48.0_f64, 68.0_f64, -43.0_f64),
                    (-68.0, 43.0, 68.0, 48.0),
                    (-68.0, -43.0, -63.0, 43.0),
                    (63.0, -43.0, 68.0, 43.0),
                ] {
                    np_dxf.push_str(&format!(
                        "0\nLINE\n8\n0\n10\n{x0:.4}\n20\n{y0:.4}\n11\n{x1:.4}\n21\n{y0:.4}\n\
                         0\nLINE\n8\n0\n10\n{x1:.4}\n20\n{y0:.4}\n11\n{x1:.4}\n21\n{y1:.4}\n\
                         0\nLINE\n8\n0\n10\n{x1:.4}\n20\n{y1:.4}\n11\n{x0:.4}\n21\n{y1:.4}\n\
                         0\nLINE\n8\n0\n10\n{x0:.4}\n20\n{y1:.4}\n11\n{x0:.4}\n21\n{y0:.4}\n"
                    ));
                }
                // 四角 Ø4 铆钉
                for &(rx, ry) in &[(-58.0_f64, -38.0_f64), (58.0, -38.0), (58.0, 38.0), (-58.0, 38.0)] {
                    np_dxf.push_str(&format!(
                        "0\nCIRCLE\n8\n0\n10\n{rx:.4}\n20\n{ry:.4}\n40\n2.2000\n"
                    ));
                }
                let sk_np = format!("Sk_NpDetail_{comp_id}");
                let dxf = format!("0\nSECTION\n2\nENTITIES\n{np_dxf}0\nENDSEC\n0\nEOF\n");
                cmd(
                    "sketch.create",
                    json!({
                        "plane": {
                            "origin": [x_abs, d[1] * (r_out + standoff + 3.5), d[2] * (r_out + standoff + 3.5)],
                            "x_dir": [1.0, 0.0, 0.0],
                            "y_dir": tang,
                        },
                        "name": sk_np,
                    }),
                )?;
                cmd(
                    "sketch.insert_dxf",
                    json!({ "sketch": sk_np, "text": dxf, "units": "mm" }),
                )?;
                cmd(
                    "solid.extrude",
                    json!({
                        "sketch": sk_np,
                        "distance": 2.0,
                        "direction": "positive",
                        "operation": "join",
                        "targets": [bname],
                    }),
                )?;
            }
            params.insert("standard".into(), json!("TSG 21-2016 / NB/T 47015-2023"));
            params.insert("standoff_mm".into(), json!(standoff));
            (cname, bname, format!("TSG 21-2016 铭牌支架 H={standoff:.0} (含边框/铆钉)"))
        }
        "sight_glass" => {
            let dn = input.dn.unwrap_or(80.0);
            let sdims = catalog::sight_glass_dims(dn);
            control::progress(0.2, &format!("创建带颈视镜 {id}：NB/T 47017-2011 DN{dn:.0}"));
            let (_cid, cname, bname) = create_component(&format!("SIGHT_GLASS_DN{dn:.0}"))?;
            let base_pt = mount_base;
            let flg_h = (sdims.total_height_mm - sdims.neck_height_mm).max(18.0);
            cmd(
                "solid.cylinder",
                json!({
                    "radius": sdims.pipe_od_mm / 2.0,
                    "height": sdims.neck_height_mm + 2.0,
                    "base": base_pt,
                    "axis": d,
                    "operation": "new",
                    "body_name": bname,
                }),
            )?;
            if !preview {
                let flg_b = format!("{bname}_flg");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": sdims.od_mm / 2.0,
                        "height": flg_h,
                        "base": [base_pt[0] + d[0] * sdims.neck_height_mm, base_pt[1] + d[1] * sdims.neck_height_mm, base_pt[2] + d[2] * sdims.neck_height_mm],
                        "axis": d,
                        "operation": "new",
                        "body_name": flg_b,
                    }),
                )?;
                cmd(
                    "solid.combine",
                    json!({
                        "target": bname,
                        "tools": [flg_b],
                        "operation": "join",
                        "keep_tools": false,
                    }),
                )?;
                // 视镜通孔视窗
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": (dn * 0.44).max(16.0),
                        "height": sdims.total_height_mm + 24.0,
                        "base": [base_pt[0] - d[0] * 10.0, base_pt[1] - d[1] * 10.0, base_pt[2] - d[2] * 10.0],
                        "axis": d,
                        "operation": "cut",
                        "targets": [bname],
                    }),
                )?;
                let pt_at = |dist: f64| {
                    [
                        base_pt[0] + d[0] * dist,
                        base_pt[1] + d[1] * dist,
                        base_pt[2] + d[2] * dist,
                    ]
                };
                let glass_r = (dn * 0.44).max(16.0);
                let face = sdims.neck_height_mm + flg_h;
                // 垫片环（玻璃与法兰之间）
                let gasket = format!("{bname}_gasket");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": glass_r + 18.0,
                        "height": 2.0,
                        "base": pt_at(face),
                        "axis": d,
                        "operation": "new",
                        "body_name": gasket,
                    }),
                )?;
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": glass_r,
                        "height": 8.0,
                        "base": pt_at(face - 2.0),
                        "axis": d,
                        "operation": "cut",
                        "targets": [gasket],
                    }),
                )?;
                // 视镜玻璃（真实圆盘，嵌在密封面内）
                let glass = format!("{bname}_glass");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": glass_r,
                        "height": 8.0,
                        "base": pt_at(face),
                        "axis": d,
                        "operation": "new",
                        "body_name": glass,
                    }),
                )?;
                // 压盖法兰（环形，带中心视窗与螺栓孔）
                let cover = format!("{bname}_cover");
                let cover_base = pt_at(face + 8.0);
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": sdims.od_mm / 2.0,
                        "height": 14.0,
                        "base": cover_base,
                        "axis": d,
                        "operation": "new",
                        "body_name": cover,
                    }),
                )?;
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": (glass_r * 0.82).max(10.0),
                        "height": 30.0,
                        "base": [
                            cover_base[0] - d[0] * 8.0,
                            cover_base[1] - d[1] * 8.0,
                            cover_base[2] - d[2] * 8.0,
                        ],
                        "axis": d,
                        "operation": "cut",
                        "targets": [cover],
                    }),
                )?;
                cut_bolt_ring(
                    &cover,
                    "sgcover",
                    cover_base,
                    d,
                    u,
                    v,
                    sdims.bolt_circle_mm * 0.5,
                    9.0,
                    sdims.bolt_count.max(4) as usize,
                    24.0,
                )?;
                // 压盖螺栓实体（贯穿法兰与压盖）：1 颗种子 + solid.pattern.circular 环形阵列（与跨中心线螺栓孔同相位）
                let bolt_r = 8.0;
                let bolt_len = flg_h + 26.0;
                let n_bolts = sdims.bolt_count.max(4);
                let r_bc = sdims.bolt_circle_mm * 0.5;
                let th0 = std::f64::consts::PI / (n_bolts as f64);
                let (cy, cz) = (th0.cos(), th0.sin());
                let bc0 = [
                    cover_base[0] + u[0] * r_bc * cy + v[0] * r_bc * cz,
                    cover_base[1] + u[1] * r_bc * cy + v[1] * r_bc * cz,
                    cover_base[2] + u[2] * r_bc * cy + v[2] * r_bc * cz,
                ];
                let bolt_seed = format!("{bname}_sgb0");
                let r_bolt = cmd(
                    "solid.cylinder",
                    json!({
                        "name": bolt_seed,
                        "radius": bolt_r,
                        "height": bolt_len,
                        "base": [
                            bc0[0] - d[0] * (flg_h + 4.0),
                            bc0[1] - d[1] * (flg_h + 4.0),
                            bc0[2] - d[2] * (flg_h + 4.0),
                        ],
                        "axis": d,
                        "operation": "join",
                        "targets": [cover],
                    }),
                )?;
                if n_bolts > 1 {
                    let feat_name = r_bolt
                        .get("feature")
                        .or_else(|| r_bolt.get("name"))
                        .and_then(|x| x.as_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or(&bolt_seed);
                    cmd(
                        "solid.pattern.circular",
                        json!({
                            "features": [feat_name],
                            "axis": { "origin": cover_base, "dir": d },
                            "count": n_bolts,
                            "angle": "360 deg",
                        }),
                    )?;
                }
                cmd(
                    "solid.combine",
                    json!({
                        "target": bname,
                        "tools": [gasket, glass, cover],
                        "operation": "join",
                        "touching": "one_body",
                        "keep_tools": false,
                    }),
                )?;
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
            let cdist = input
                .center_distance_mm
                .unwrap_or(800.0)
                .clamp(150.0, 6000.0);
            let pipe_od = catalog::pipe_od(dn, "A").unwrap_or(26.9);
            control::progress(0.2, &format!("创建液位计 {id}：L={cdist:.0} DN{dn:.0}"));
            let (_cid, cname, bname) = create_component(&format!("LEVEL_GAUGE_L{cdist:.0}"))?;
            let x1 = x_abs - cdist / 2.0;
            let x2 = x_abs + cdist / 2.0;
            // 下接管
            cmd(
                "solid.cylinder",
                json!({
                    "radius": pipe_od / 2.0,
                    "height": 150.0,
                    "base": [x1, d[1] * r_out, d[2] * r_out],
                    "axis": d,
                    "operation": "new",
                    "body_name": bname,
                }),
            )?;
            if !preview {
                // 上接管
                let top_b = format!("{bname}_top");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": pipe_od / 2.0,
                        "height": 150.0,
                        "base": [x2, d[1] * r_out, d[2] * r_out],
                        "axis": d,
                        "operation": "new",
                        "body_name": top_b,
                    }),
                )?;
                // 液位计玻璃管（外管 + 内孔，真实透明管几何）
                let col_b = format!("{bname}_col");
                let r_col = r_out + 150.0;
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": 18.0,
                        "height": cdist,
                        "base": [x1, d[1] * r_col, d[2] * r_col],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "new",
                        "body_name": col_b,
                    }),
                )?;
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": 11.0,
                        "height": cdist + 2.0,
                        "base": [x1 - 1.0, d[1] * r_col, d[2] * r_col],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [col_b],
                    }),
                )?;
                // 上下阀门：阀体 + 手轮
                let mut valve_bodies = Vec::new();
                for (vi, xv) in [x1, x2].iter().enumerate() {
                    let vb = format!("{bname}_valve{vi}");
                    let rv = r_out + 90.0;
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": 42.0,
                            "height": 110.0,
                            "base": [*xv, d[1] * rv, d[2] * rv],
                            "axis": d,
                            "operation": "new",
                            "body_name": vb,
                        }),
                    )?;
                    let hw = format!("{bname}_hw{vi}");
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": 55.0,
                            "height": 8.0,
                            "base": [*xv, d[1] * (rv + 105.0), d[2] * (rv + 105.0)],
                            "axis": d,
                            "operation": "new",
                            "body_name": hw,
                        }),
                    )?;
                    cmd(
                        "solid.combine",
                        json!({
                            "target": vb,
                            "tools": [hw],
                            "operation": "join",
                            "keep_tools": false,
                        }),
                    )?;
                    valve_bodies.push(vb);
                }
                // 刻度板（沿玻璃管全长，切向偏移）
                let scale_b = format!("{bname}_scale");
                extrude_radial_plate(
                    &format!("Sk_LGScale_{bname}"),
                    r_col + 28.0,
                    r_col + 31.0,
                    60.0,
                    input.angle_deg,
                    x1,
                    cdist,
                    "new",
                    &scale_b,
                )?;
                let flg1_b = format!("{bname}_flg1");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": 47.5,
                        "height": 14.0,
                        "base": [x1, d[1] * (r_out + 110.0), d[2] * (r_out + 110.0)],
                        "axis": d,
                        "operation": "new",
                        "body_name": flg1_b,
                    }),
                )?;
                let flg2_b = format!("{bname}_flg2");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": 47.5,
                        "height": 14.0,
                        "base": [x2, d[1] * (r_out + 110.0), d[2] * (r_out + 110.0)],
                        "axis": d,
                        "operation": "new",
                        "body_name": flg2_b,
                    }),
                )?;
                let mut lg_tools = vec![top_b, col_b, flg1_b, flg2_b, scale_b];
                lg_tools.extend(valve_bodies);
                cmd(
                    "solid.combine",
                    json!({
                        "target": bname,
                        "tools": lg_tools,
                        "operation": "join",
                        "touching": "one_body",
                        "keep_tools": false,
                    }),
                )?;
                // 液位计上下配对法兰均布 4×Ø14 螺栓孔 + 缠绕垫片 + 螺柱双螺母阵列（K=65）
                let lg_f1 = [x1, d[1] * (r_out + 110.0), d[2] * (r_out + 110.0)];
                let lg_f2 = [x2, d[1] * (r_out + 110.0), d[2] * (r_out + 110.0)];
                cut_bolt_ring(&bname, "lg1", lg_f1, d, u, v, 32.5, 7.0, 4, 14.0)?;
                cut_bolt_ring(&bname, "lg2", lg_f2, d, u, v, 32.5, 7.0, 4, 14.0)?;
                add_flange_fasteners_and_gasket(&bname, "lg1", lg_f1, d, u, v, 29.0, pipe_od * 0.42, 32.5, 7.0, 4, 14.0)?;
                add_flange_fasteners_and_gasket(&bname, "lg2", lg_f2, d, u, v, 29.0, pipe_od * 0.42, 32.5, 7.0, 4, 14.0)?;
            }
            params.insert("dn".into(), json!(dn));
            params.insert("center_distance_mm".into(), json!(cdist));
            params.insert("standard".into(), json!("HG/T 21588-1995 / HG/T 21589-1995 / HG/T 21590-1995 / HG/T 21584-1996"));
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
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": 6.0,
                        "height": 30.0,
                        "base": [x_abs, d[1] * r_h - tang[1] * 15.0, d[2] * r_h - tang[2] * 15.0],
                        "axis": tang,
                        "operation": "cut",
                        "targets": [bname],
                    }),
                )?;
            }
            params.insert("standard".into(), json!("HG/T 20675-1990"));
            (cname, bname, "HG/T 20675-1990 接地板 50×50×8 (Ø12孔)".to_string())
        }
        "safety_valve" => {
            let dn = input.dn.unwrap_or(50.0).round() as u32;
            let pn = input.pn_bar.unwrap_or(16);
            let sv = crate::fittings_safety_data::find_safety_valve(dn, pn).ok_or_else(|| {
                invalid("dn", format!("GB/T 12243-2021 未找到 DN{dn} PN{pn} 弹簧安全阀"))
            })?;
            control::progress(
                0.2,
                &format!(
                    "创建弹簧安全阀 {id}：{} DN{}×DN{}",
                    sv.standard, sv.inlet_dn_mm, sv.outlet_dn_mm
                ),
            );
            let (_cid, cname, bname) =
                create_component(&format!("SAFETY_VALVE_DN{}", sv.inlet_dn_mm))?;
            let in_r = (sv.inlet_dn_mm as f64 * 0.55).max(18.0);
            let out_r = (sv.outlet_dn_mm as f64 * 0.55).max(24.0);
            let flg_in_r = (sv.inlet_dn_mm as f64 * 1.1 + 35.0).min(170.0);
            let flg_out_r = (sv.outlet_dn_mm as f64 * 1.05 + 35.0).min(195.0);
            // 入口法兰 + 入口颈
            cmd(
                "solid.cylinder",
                json!({
                    "radius": in_r,
                    "height": sv.inlet_to_center_mm,
                    "base": mount_base,
                    "axis": d,
                    "operation": "new",
                    "body_name": bname,
                }),
            )?;
            if !preview {
                let pt = |dist: f64| {
                    [
                        mount_base[0] + d[0] * dist,
                        mount_base[1] + d[1] * dist,
                        mount_base[2] + d[2] * dist,
                    ]
                };
                let flg_in = format!("{bname}_fin");
                cmd(
                    "solid.cylinder",
                    json!({ "radius": flg_in_r, "height": 20.0, "base": mount_base, "axis": d, "operation": "new", "body_name": flg_in }),
                )?;
                // 上阀盖弹簧筒
                let bonnet = format!("{bname}_bonnet");
                let bonnet_h = (sv.inlet_to_center_mm * 1.45).max(160.0);
                cmd(
                    "solid.cylinder",
                    json!({ "radius": in_r * 1.25, "height": bonnet_h, "base": pt(sv.inlet_to_center_mm - 10.0), "axis": d, "operation": "new", "body_name": bonnet }),
                )?;
                // 阀盖内腔（弹簧室），保留顶部 20 mm 壁厚
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": in_r * 1.02,
                        "height": bonnet_h - 20.0,
                        "base": pt(sv.inlet_to_center_mm - 9.0),
                        "axis": d,
                        "operation": "cut",
                        "targets": [bonnet],
                    }),
                )?;
                // 阀座、阀瓣、阀杆、弹簧、杠杆
                let seat = format!("{bname}_seat");
                cmd(
                    "solid.cylinder",
                    json!({ "radius": in_r * 0.92, "height": 12.0, "base": pt(sv.inlet_to_center_mm - 10.0), "axis": d, "operation": "new", "body_name": seat }),
                )?;
                let disc = format!("{bname}_disc");
                cmd(
                    "solid.cylinder",
                    json!({ "radius": in_r * 0.80, "height": 8.0, "base": pt(sv.inlet_to_center_mm + 2.0), "axis": d, "operation": "new", "body_name": disc }),
                )?;
                let stem = format!("{bname}_stem");
                cmd(
                    "solid.cylinder",
                    json!({ "radius": 6.0, "height": bonnet_h * 0.72, "base": pt(sv.inlet_to_center_mm + 10.0), "axis": d, "operation": "new", "body_name": stem }),
                )?;
                let spring = format!("{bname}_spring");
                cmd(
                    "solid.coil",
                    json!({
                        "diameter": in_r * 1.45,
                        "height": bonnet_h * 0.58,
                        "revolutions": 6.0,
                        "section_size": (in_r * 0.18).max(5.0),
                        "base": pt(sv.inlet_to_center_mm + 22.0),
                        "axis": d,
                        "start_angle": 0.0,
                        "operation": "new",
                        "body_name": spring,
                    }),
                )?;
                let lever = format!("{bname}_lever");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": 8.0,
                        "height": in_r * 3.0,
                        "base": [
                            mount_base[0] + d[0] * (sv.inlet_to_center_mm + bonnet_h * 0.98) - u[0] * in_r * 1.5,
                            mount_base[1] + d[1] * (sv.inlet_to_center_mm + bonnet_h * 0.98) - u[1] * in_r * 1.5,
                            mount_base[2] + d[2] * (sv.inlet_to_center_mm + bonnet_h * 0.98) - u[2] * in_r * 1.5,
                        ],
                        "axis": u,
                        "operation": "new",
                        "body_name": lever,
                    }),
                )?;
                // 侧出口管 + 出口法兰（沿 u 方向）
                let c_pt = pt(sv.inlet_to_center_mm);
                let out_pipe = format!("{bname}_out");
                cmd(
                    "solid.cylinder",
                    json!({ "radius": out_r, "height": sv.outlet_to_center_mm, "base": c_pt, "axis": u, "operation": "new", "body_name": out_pipe }),
                )?;
                let out_end = [
                    c_pt[0] + u[0] * (sv.outlet_to_center_mm - 20.0),
                    c_pt[1] + u[1] * (sv.outlet_to_center_mm - 20.0),
                    c_pt[2] + u[2] * (sv.outlet_to_center_mm - 20.0),
                ];
                let flg_out = format!("{bname}_fout");
                cmd(
                    "solid.cylinder",
                    json!({ "radius": flg_out_r, "height": 20.0, "base": out_end, "axis": u, "operation": "new", "body_name": flg_out }),
                )?;
                cmd(
                    "solid.combine",
                    json!({
                        "target": bname,
                        "tools": [flg_in, bonnet, out_pipe, flg_out, seat, disc, stem, spring, lever],
                        "operation": "join",
                        "keep_tools": false,
                    }),
                )?;
                // 入口通道与出口通道
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": in_r * 0.72,
                        "height": sv.inlet_to_center_mm + 16.0,
                        "base": [mount_base[0] - d[0] * 2.0, mount_base[1] - d[1] * 2.0, mount_base[2] - d[2] * 2.0],
                        "axis": d,
                        "operation": "cut",
                        "targets": [bname],
                    }),
                )?;
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": out_r * 0.72,
                        "height": sv.outlet_to_center_mm + 4.0,
                        "base": [c_pt[0] - u[0] * 2.0, c_pt[1] - u[1] * 2.0, c_pt[2] - u[2] * 2.0],
                        "axis": u,
                        "operation": "cut",
                        "targets": [bname],
                    }),
                )?;
                let n_in = if sv.inlet_dn_mm >= 100 { 8 } else { 4 };
                let hr_in = if sv.inlet_dn_mm >= 50 { 9.0 } else { 7.0 };
                cut_bolt_ring(&bname, "svin", mount_base, d, u, v, flg_in_r * 0.76, hr_in, n_in, 20.0)?;
                add_flange_fasteners_and_gasket(&bname, "svin", mount_base, d, u, v, flg_in_r * 0.62, in_r * 0.72, flg_in_r * 0.76, hr_in, n_in, 20.0)?;
                let n_out = if sv.outlet_dn_mm >= 100 { 8 } else { 4 };
                let hr_out = if sv.outlet_dn_mm >= 50 { 9.0 } else { 7.0 };
                cut_bolt_ring(&bname, "svout", out_end, u, d, v, flg_out_r * 0.76, hr_out, n_out, 20.0)?;
                add_flange_fasteners_and_gasket(&bname, "svout", out_end, u, d, v, flg_out_r * 0.62, out_r * 0.72, flg_out_r * 0.76, hr_out, n_out, 20.0)?;
            }
            params.insert("standard".into(), json!(sv.standard));
            params.insert("dn".into(), json!(sv.inlet_dn_mm));
            params.insert("outlet_dn_mm".into(), json!(sv.outlet_dn_mm));
            params.insert("pn_bar".into(), json!(sv.pn_bar));
            params.insert("mass_kg".into(), json!(sv.unit_weight_kg));
            (
                cname,
                bname,
                format!(
                    "{} DN{}×{} PN{}",
                    sv.standard, sv.inlet_dn_mm, sv.outlet_dn_mm, sv.pn_bar
                ),
            )
        }
        "breather_valve" | "flame_arrestor" => {
            let is_br = atype == "breather_valve";
            let dkind = if is_br { "BREATHER" } else { "ARRESTOR" };
            let dn = input.dn.unwrap_or(100.0).round() as u32;
            let rec = crate::fittings_safety_data::find_breather_arrestor(dkind, dn)
                .ok_or_else(|| invalid("dn", format!("未找到 DN{dn} 规格")))?;
            let label = if is_br { "呼吸阀" } else { "阻火器" };
            control::progress(
                0.2,
                &format!("创建{label} {id}：{} DN{}", rec.standard, rec.dn_mm),
            );
            let (_cid, cname, bname) = create_component(&format!("{dkind}_DN{}", rec.dn_mm))?;
            let flg_r = (rec.dn_mm as f64 * 0.95 + 40.0).min(rec.outer_dia_mm * 0.5);
            let pt = |dist: f64| {
                [
                    mount_base[0] + d[0] * dist,
                    mount_base[1] + d[1] * dist,
                    mount_base[2] + d[2] * dist,
                ]
            };
            // 底部法兰
            cmd(
                "solid.cylinder",
                json!({ "radius": flg_r, "height": 22.0, "base": mount_base, "axis": d, "operation": "new", "body_name": bname }),
            )?;
            if !preview {
                let mut tools = Vec::new();
                if is_br {
                    // 阀体 + 顶部防雨帽
                    let body_h = (rec.total_height_mm - 52.0).max(120.0);
                    let vb = format!("{bname}_vb");
                    cmd(
                        "solid.cylinder",
                        json!({ "radius": rec.outer_dia_mm * 0.36, "height": body_h, "base": pt(20.0), "axis": d, "operation": "new", "body_name": vb }),
                    )?;
                    tools.push(vb);
                    let cap = format!("{bname}_cap");
                    cmd(
                        "solid.cylinder",
                        json!({ "radius": rec.outer_dia_mm * 0.5, "height": 34.0, "base": pt(rec.total_height_mm - 34.0), "axis": d, "operation": "new", "body_name": cap }),
                    )?;
                    tools.push(cap);
                } else {
                    // 阻火芯壳体 + 顶部法兰
                    let core_h = (rec.total_height_mm - 44.0).max(80.0);
                    let core = format!("{bname}_core");
                    cmd(
                        "solid.cylinder",
                        json!({ "radius": rec.outer_dia_mm * 0.5, "height": core_h, "base": pt(20.0), "axis": d, "operation": "new", "body_name": core }),
                    )?;
                    tools.push(core);
                    let top_f = format!("{bname}_topf");
                    cmd(
                        "solid.cylinder",
                        json!({ "radius": flg_r, "height": 22.0, "base": pt(rec.total_height_mm - 22.0), "axis": d, "operation": "new", "body_name": top_f }),
                    )?;
                    tools.push(top_f);
                }
                cmd(
                    "solid.combine",
                    json!({
                        "target": bname,
                        "tools": tools,
                        "operation": "join",
                        "keep_tools": false,
                    }),
                )?;
                let n_b = if rec.dn_mm >= 100 { 8 } else { 4 };
                let hr_b = if rec.dn_mm >= 50 { 9.0 } else { 7.0 };
                let bore_r = (rec.dn_mm as f64 * 0.45).max(16.0);
                cut_bolt_ring(&bname, "bot", mount_base, d, u, v, flg_r * 0.78, hr_b, n_b, 22.0)?;
                add_flange_fasteners_and_gasket(&bname, "bot", mount_base, d, u, v, flg_r * 0.64, bore_r, flg_r * 0.78, hr_b, n_b, 22.0)?;
                if !is_br {
                    let top_p = pt(rec.total_height_mm - 22.0);
                    cut_bolt_ring(&bname, "top", top_p, d, u, v, flg_r * 0.78, hr_b, n_b, 22.0)?;
                    add_flange_fasteners_and_gasket(&bname, "top", top_p, d, u, v, flg_r * 0.64, bore_r, flg_r * 0.78, hr_b, n_b, 22.0)?;
                }
            }
            params.insert("standard".into(), json!(rec.standard));
            params.insert("dn".into(), json!(rec.dn_mm));
            params.insert("outer_dia_mm".into(), json!(rec.outer_dia_mm));
            params.insert("total_height_mm".into(), json!(rec.total_height_mm));
            params.insert("mass_kg".into(), json!(rec.unit_weight_kg));
            (
                cname,
                bname,
                format!(
                    "{} DN{} Ø{:.0}×H{:.0}",
                    rec.standard, rec.dn_mm, rec.outer_dia_mm, rec.total_height_mm
                ),
            )
        }
        "platform" => {
            if is_head {
                return Err(invalid("parent_id", "操作平台仅支持安装在筒节（shell）上"));
            }
            let sei_p = crate::vcad_platform_data::SEI_PLATFORM;
            let width = input.platform_width_mm.unwrap_or(sei_p.tread_depth_mm);
            if !(600.0..=1500.0).contains(&width) {
                return Err(invalid(
                    "platform_width_mm",
                    "GB 4053.3 / SEI D-CV510901C 平台宽度需在 600 ~ 1500 mm 之间",
                ));
            }
            let arc_deg = input.platform_arc_deg.unwrap_or(180.0);
            if !(45.0..=360.0).contains(&arc_deg) {
                return Err(invalid("platform_arc_deg", "平台包角需在 45° ~ 360° 之间"));
            }
            let gap = input
                .standoff_mm
                .unwrap_or(sei_p.opening_clearance_mm)
                .clamp(20.0, 200.0);
            let r_in = r_out + gap;
            let r_ext = r_in + width;
            let deck_t = sei_p.edge_angle_thick_mm;
            let rail_h = sei_p.rail_height_mm;
            let arc_rad = arc_deg.to_radians();
            let full_ring = arc_deg >= 355.0;
            control::progress(
                0.2,
                &format!("创建操作平台 {id}：GB 4053.3 W={width:.0} {arc_deg:.0}°"),
            );
            let (comp_id, cname, bname) =
                create_component(&format!("PLATFORM_W{width:.0}_{arc_deg:.0}D"))?;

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
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": r_ext,
                        "height": deck_t,
                        "base": [x_abs, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "new",
                        "body_name": bname,
                    }),
                )?;
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": r_in,
                        "height": deck_t + 20.0,
                        "base": [x_abs - 10.0, 0.0, 0.0],
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "cut",
                        "targets": [bname],
                    }),
                )?;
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
            let n_spans = (arc_len_out / sei_p.post_spacing_mm)
                .ceil()
                .clamp(2.0, 16.0) as usize;
            let n_brackets = (arc_len_out / 1200.0).ceil().clamp(2.0, 8.0) as usize;

            if !preview {
                let mut tools: Vec<String> = Vec::new();
                let post_r = r_ext - 20.0;
                let post_count = if full_ring { n_spans } else { n_spans + 1 };
                let mut post_angles = Vec::with_capacity(post_count);
                for i in 0..post_count {
                    post_angles.push(a_start + arc_deg * (i as f64) / (n_spans as f64));
                }
                // 立杆：1 根种子 + 环形阵列（绕筒体轴线，正向），管径取 SEI D-CV510901C φ38×2.5
                let p0b = format!("{bname}_p0");
                cmd(
                    "solid.cylinder",
                    json!({
                        "radius": sei_p.rail_tube_diameter_mm * 0.5,
                        "height": rail_h,
                        "base": pt3_at(x_abs + deck_t - 1.0, post_angles[0], post_r),
                        "axis": [1.0, 0.0, 0.0],
                        "operation": "new",
                        "body_name": p0b,
                    }),
                )?;
                tools.push(p0b.clone());
                if post_count > 1 {
                    let rep = cmd(
                        "solid.pattern.circular",
                        json!({
                            "bodies": [p0b],
                            "axis": { "origin": [0.0, 0.0, 0.0], "dir": [1.0, 0.0, 0.0] },
                            "count": post_count,
                            "angle": format!("{:.6} deg", arc_deg),
                            "reversed": true,
                            "body_name_template": format!("{bname}_p{{i}}"),
                            "body_name_start": 1,
                        }),
                    )?;
                    if let Some(arr) = rep.get("created_bodies").and_then(|v| v.as_array()) {
                        for v in arr {
                            if let Some(n) = v.as_str() {
                                tools.push(n.to_string());
                            }
                        }
                    }
                }

                // 2. 顶部扶手（H=1050）与中间横杆（H=525）：1 段种子 + 环形阵列
                let a0 = post_angles[0];
                let a1 = if full_ring {
                    post_angles[1 % post_count]
                } else {
                    post_angles[1]
                };
                for &(h_off, rad, tag) in &[(rail_h, 16.0, "tr"), (525.0, 12.5, "mr")] {
                    let p0 = pt3_at(x_abs + deck_t + h_off, a0, post_r);
                    let p1 = pt3_at(x_abs + deck_t + h_off, a1, post_r);
                    let dv = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
                    let seg_l = (dv[0] * dv[0] + dv[1] * dv[1] + dv[2] * dv[2]).sqrt();
                    if seg_l > 1.0 {
                        let rb = format!("{bname}_{tag}0");
                        cmd(
                            "solid.cylinder",
                            json!({
                                "radius": rad,
                                "height": seg_l,
                                "base": p0,
                                "axis": [dv[0] / seg_l, dv[1] / seg_l, dv[2] / seg_l],
                                "operation": "new",
                                "body_name": rb,
                            }),
                        )?;
                        tools.push(rb.clone());
                        if n_spans > 1 {
                            // 每段张角 = arc/n，n 份首尾相接：总跨角 arc*(n-1)/n
                            let span = arc_deg * (n_spans as f64 - 1.0) / (n_spans as f64);
                            let rep = cmd(
                                "solid.pattern.circular",
                                json!({
                                    "bodies": [rb],
                                    "axis": { "origin": [0.0, 0.0, 0.0], "dir": [1.0, 0.0, 0.0] },
                                    "count": n_spans,
                                    "angle": format!("{:.6} deg", span),
                                    "reversed": true,
                                    "body_name_template": format!("{bname}_{tag}{{i}}"),
                                    "body_name_start": 1,
                                }),
                            )?;
                            if let Some(arr) = rep.get("created_bodies").and_then(|v| v.as_array())
                            {
                                for v in arr {
                                    if let Some(n) = v.as_str() {
                                        tools.push(n.to_string());
                                    }
                                }
                            }
                        }
                    }
                }

                // 3. 踢脚板（H=100 mm，沿外缘）
                let kick_b = format!("{bname}_kick");
                if full_ring {
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": r_ext,
                            "height": 100.0,
                            "base": [x_abs + deck_t - 1.0, 0.0, 0.0],
                            "axis": [1.0, 0.0, 0.0],
                            "operation": "new",
                            "body_name": kick_b,
                        }),
                    )?;
                    cmd(
                        "solid.cylinder",
                        json!({
                            "radius": r_ext - 6.0,
                            "height": 120.0,
                            "base": [x_abs + deck_t - 10.0, 0.0, 0.0],
                            "axis": [1.0, 0.0, 0.0],
                            "operation": "cut",
                            "targets": [kick_b],
                        }),
                    )?;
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

                // 4. 平台下部精细化三角斜撑牛腿：1 块种子 + solid.pattern.circular 环形阵列（最多 24 次→4 次调用）
                let brk0_ang = if n_brackets == 1 {
                    input.angle_deg
                } else {
                    a_start
                }
                .rem_euclid(360.0);
                let bb0 = format!("{bname}_brk0");
                extrude_radial_gusset(
                    &format!("Sk_PlatBrk_{comp_id}_0"),
                    r_out - 2.0,
                    r_ext - 40.0,
                    8.0,
                    8.0,
                    brk0_ang,
                    x_abs - 320.0,
                    322.0,
                    &bb0,
                )?;
                tools.push(bb0.clone());
                if n_brackets > 1 {
                    let brk_span = if full_ring { 360.0 } else { arc_deg };
                    let rep_b = cmd(
                        "solid.pattern.circular",
                        json!({
                            "bodies": [bb0],
                            "axis": { "origin": [0.0, 0.0, 0.0], "dir": [1.0, 0.0, 0.0] },
                            "count": n_brackets,
                            "angle": format!("{:.6} deg", brk_span),
                            "reversed": true,
                            "body_name_template": format!("{bname}_brk{{i}}"),
                            "body_name_start": 1,
                        }),
                    )?;
                    if let Some(arr) = rep_b.get("created_bodies").and_then(|v| v.as_array()) {
                        for v in arr {
                            if let Some(n) = v.as_str() {
                                tools.push(n.to_string());
                            }
                        }
                    }
                }

                cmd(
                    "solid.combine",
                    json!({
                        "target": bname,
                        "tools": tools,
                        "operation": "join",
                        "touching": "one_body",
                        "keep_tools": false,
                    }),
                )?;
            }

            let area_m2 = 0.5 * (r_ext * r_ext - r_in * r_in) * arc_rad * 1e-6;
            let mass_kg = area_m2 * 58.0 + (arc_len_out * 1e-3) * 18.0 + (n_brackets as f64) * 12.0;
            params.insert("standard".into(), json!("GB 4053.3-2009 / SEI D-CV510901C-2024"));
            params.insert("platform_width_mm".into(), json!(width));
            params.insert("platform_arc_deg".into(), json!(arc_deg));
            params.insert(
                "platform_area_m2".into(),
                json!((area_m2 * 100.0).round() / 100.0),
            );
            params.insert("rail_height_mm".into(), json!(rail_h));
            params.insert("bracket_count".into(), json!(n_brackets));
            params.insert("mass_kg".into(), json!((mass_kg * 10.0).round() / 10.0));
            (
                cname,
                bname,
                format!("GB 4053.3-2009 / {} W={width:.0} {arc_deg:.0}° ({area_m2:.2}m²)", crate::vcad_platform_data::PLATFORM_STD_CODE),
            )
        }
        "ladder" => {
            if is_head {
                return Err(invalid("parent_id", "钢直梯仅支持安装在筒节（shell）上"));
            }
            let sei_l = crate::vcad_platform_data::SEI_LADDER;
            let sei_c = crate::vcad_platform_data::SEI_CAGE;
            let len = input.ladder_length_mm.unwrap_or(3600.0);
            if !(600.0..=15000.0).contains(&len) {
                return Err(invalid(
                    "ladder_length_mm",
                    "GB 4053.1-2009 / SEI D-CV510901C-2024 钢直梯高度需在 600 ~ 15000 mm 之间",
                ));
            }
            let standoff = input.standoff_mm.unwrap_or(200.0).clamp(150.0, 400.0);
            let with_cage = input.with_cage.unwrap_or(len > 3000.0);
            let half_w = sei_l.width_mm * 0.5; // SEI D-CV510901C-2024 梯宽 500 mm（250|250）
            let rung_pitch = sei_l.rung_spacing_mm;
            let rung_count = (len / rung_pitch).floor().max(2.0) as usize;
            let r_lad = r_out + standoff;
            let tang = [0.0, d[2], -d[1]];
            let pt_rt =
                |x: f64, r: f64, s: f64| [x, d[1] * r + tang[1] * s, d[2] * r + tang[2] * s];
            let dxf_wrap = |body: &str| format!("0\nSECTION\n2\nENTITIES\n{body}0\nENDSEC\n0\nEOF\n");
            let dxf_circle = |cx: f64, cy: f64, r: f64| {
                format!("0\nCIRCLE\n8\n0\n10\n{cx:.4}\n20\n{cy:.4}\n40\n{r:.4}\n")
            };
            let dxf_rect = |x0: f64, y0: f64, x1: f64, y1: f64| {
                format!(
                    "0\nLINE\n8\n0\n10\n{x0:.4}\n20\n{y0:.4}\n11\n{x1:.4}\n21\n{y0:.4}\n\
                     0\nLINE\n8\n0\n10\n{x1:.4}\n20\n{y0:.4}\n11\n{x1:.4}\n21\n{y1:.4}\n\
                     0\nLINE\n8\n0\n10\n{x1:.4}\n20\n{y1:.4}\n11\n{x0:.4}\n21\n{y1:.4}\n\
                     0\nLINE\n8\n0\n10\n{x0:.4}\n20\n{y1:.4}\n11\n{x0:.4}\n21\n{y0:.4}\n"
                )
            };
            control::progress(0.2, &format!("创建钢直梯 {id}：GB 4053.1-2009 L={len:.0}"));
            let (cid, cname, bname) = create_component(&format!("LADDER_L{len:.0}"))?;

            // 1. 左、右双梯梁（SEI 60×10 扁钢截面，单张 YZ 草图一次挤出，仅 3 次调用）
            {
                let mut rail_dxf = String::new();
                for &side in &[-half_w, half_w] {
                    let corners = [
                        pt_rt(0.0, r_lad - 30.0, side - 5.0),
                        pt_rt(0.0, r_lad + 30.0, side - 5.0),
                        pt_rt(0.0, r_lad + 30.0, side + 5.0),
                        pt_rt(0.0, r_lad - 30.0, side + 5.0),
                    ];
                    for k in 0..4 {
                        let a = corners[k];
                        let b = corners[(k + 1) % 4];
                        rail_dxf.push_str(&format!(
                            "0\nLINE\n8\n0\n10\n{:.4}\n20\n{:.4}\n11\n{:.4}\n21\n{:.4}\n",
                            a[1], a[2], b[1], b[2]
                        ));
                    }
                }
                let sk_r = format!("Sk_LadRail_{cid}");
                cmd("sketch.create", json!({ "plane": "YZ", "name": sk_r }))?;
                cmd(
                    "sketch.insert_dxf",
                    json!({ "sketch": sk_r, "text": dxf_wrap(&rail_dxf), "units": "mm" }),
                )?;
                cmd(
                    "solid.extrude",
                    json!({
                        "sketch": sk_r,
                        "distance": len,
                        "start_offset": x_abs,
                        "direction": "positive",
                        "operation": "new",
                        "body_name": bname,
                    }),
                )?;
            }

            if !preview {
                let mut tools: Vec<String> = Vec::new();

                // 2. 全数量 Ø20 踏棍（GB 4053.1-2009 / SEI D-CV510901C-2024，300 mm 步距）：单张 DXF 一次挤出（50次→3次）
                {
                    let mut rung_dxf = String::new();
                    let rr = sei_l.rung_diameter_mm * 0.5;
                    for i in 0..rung_count {
                        let xr = (i as f64 + 0.5) * len / (rung_count as f64);
                        rung_dxf.push_str(&dxf_circle(xr, 0.0, rr));
                    }
                    let sk_rg = format!("Sk_LadRungs_{cid}");
                    let rb = format!("{bname}_rungs");
                    cmd(
                        "sketch.create",
                        json!({
                            "plane": {
                                "origin": pt_rt(x_abs, r_lad, half_w),
                                "x_dir": [1.0, 0.0, 0.0],
                                "y_dir": d,
                            },
                            "name": sk_rg,
                        }),
                    )?;
                    cmd(
                        "sketch.insert_dxf",
                        json!({ "sketch": sk_rg, "text": dxf_wrap(&rung_dxf), "units": "mm" }),
                    )?;
                    cmd(
                        "solid.extrude",
                        json!({
                            "sketch": sk_rg,
                            "distance": half_w * 2.0,
                            "direction": "positive",
                            "operation": "new",
                            "body_name": rb,
                        }),
                    )?;
                    tools.push(rb);
                }

                // 3. 撑脚拉杆（每 1500 mm 一对，首尾必设）：单张 DXF 一次挤出（20次→3次）
                {
                    let n_ties = ((len / 1500.0).ceil() as usize + 1).clamp(2, 10);
                    let mut tie_dxf = String::new();
                    for i in 0..n_ties {
                        let xt = len * (i as f64) / ((n_ties - 1) as f64);
                        for &side in &[-half_w, half_w] {
                            tie_dxf.push_str(&dxf_rect(xt - 20.0, side - 6.0, xt + 20.0, side + 6.0));
                        }
                    }
                    let sk_t = format!("Sk_LadTies_{cid}");
                    let tb = format!("{bname}_ties");
                    cmd(
                        "sketch.create",
                        json!({
                            "plane": {
                                "origin": pt_rt(x_abs, r_out - 2.0, 0.0),
                                "x_dir": [1.0, 0.0, 0.0],
                                "y_dir": tang,
                            },
                            "name": sk_t,
                        }),
                    )?;
                    cmd(
                        "sketch.insert_dxf",
                        json!({ "sketch": sk_t, "text": dxf_wrap(&tie_dxf), "units": "mm" }),
                    )?;
                    cmd(
                        "solid.extrude",
                        json!({
                            "sketch": sk_t,
                            "distance": standoff + 4.0,
                            "direction": "positive",
                            "operation": "new",
                            "body_name": tb,
                        }),
                    )?;
                    tools.push(tb);
                }

                // 4. GB 4053.1-2009 / SEI D-CV510901C-2024 Ø700 安全护笼（立杆 + 光滑弧形扁钢护笼圈，151次→8次）
                if with_cage && len > 2100.0 {
                    let x_c0 = x_abs + 2100.0;
                    let x_c1 = x_abs + len + sei_l.handrail_height_mm;
                    let cage_h = (x_c1 - x_c0).max(600.0);
                    let r_cage = sei_c.depth_mm * 0.5;
                    let r_center = r_lad;
                    let hoop_angles: [f64; 7] = [-90.0, -60.0, -30.0, 0.0, 30.0, 60.0, 90.0];

                    // 4a) 7 根护笼立杆：单张 YZ DXF 一次挤出（7次→3次）
                    let mut cv_dxf = String::new();
                    for &deg in &hoop_angles {
                        let rad = deg.to_radians();
                        let p = pt_rt(0.0, r_center + r_cage * rad.cos(), r_cage * rad.sin());
                        cv_dxf.push_str(&dxf_circle(p[1], p[2], 10.0));
                    }
                    let sk_cv = format!("Sk_LadCageV_{cid}");
                    let cv_b = format!("{bname}_cv");
                    cmd("sketch.create", json!({ "plane": "YZ", "name": sk_cv }))?;
                    cmd(
                        "sketch.insert_dxf",
                        json!({ "sketch": sk_cv, "text": dxf_wrap(&cv_dxf), "units": "mm" }),
                    )?;
                    cmd(
                        "solid.extrude",
                        json!({
                            "sketch": sk_cv,
                            "distance": cage_h,
                            "start_offset": x_c0,
                            "direction": "positive",
                            "operation": "new",
                            "body_name": cv_b,
                        }),
                    )?;
                    tools.push(cv_b);

                    // 4b) 全部水平护笼圈（50×6 扁钢，间距 900 mm）：单张 XY 草图一次回转 190° + 平移旋转就位（144次→5次）
                    let n_hoops = ((cage_h / sei_c.hoop_spacing_mm).ceil() as usize + 1).clamp(2, 24);
                    let mut ch_dxf = String::new();
                    for h in 0..n_hoops {
                        let xh = x_c0 + cage_h * (h as f64) / ((n_hoops - 1) as f64);
                        ch_dxf.push_str(&dxf_rect(xh - 25.0, r_cage - 3.0, xh + 25.0, r_cage + 3.0));
                    }
                    let sk_ch = format!("Sk_LadCageH_{cid}");
                    let ch_b = format!("{bname}_ch");
                    cmd("sketch.create", json!({ "plane": "XY", "name": sk_ch }))?;
                    cmd(
                        "sketch.insert_dxf",
                        json!({ "sketch": sk_ch, "text": dxf_wrap(&ch_dxf), "units": "mm" }),
                    )?;
                    cmd(
                        "solid.revolve",
                        json!({
                            "sketch": sk_ch,
                            "axis": { "type": "world", "axis": "X" },
                            "angle": 190.0,
                            "symmetric": true,
                            "profiles": "all",
                            "operation": "new",
                            "body_name": ch_b,
                        }),
                    )?;
                    if input.angle_deg.abs() > 1e-6 {
                        cmd(
                            "solid.move",
                            json!({
                                "bodies": [ch_b],
                                "rotate": {
                                    "origin": [0.0, 0.0, 0.0],
                                    "axis": [1.0, 0.0, 0.0],
                                    "angle": -input.angle_deg,
                                },
                            }),
                        )?;
                    }
                    cmd(
                        "solid.move",
                        json!({
                            "bodies": [ch_b],
                            "translate": [0.0, d[1] * r_center, d[2] * r_center],
                        }),
                    )?;
                    tools.push(ch_b);
                }

                cmd(
                    "solid.combine",
                    json!({
                        "target": bname,
                        "tools": tools,
                        "operation": "join",
                        "touching": "one_body",
                        "keep_tools": false,
                    }),
                )?;
            }

            let cage_len_m = if with_cage && len > 2100.0 {
                (len + 1050.0 - 2100.0).max(0.0) * 1e-3
            } else {
                0.0
            };
            let mass_kg = (len * 1e-3) * 16.0 + cage_len_m * 22.0;
            params.insert("standard".into(), json!("GB 4053.1-2009 / SEI D-CV510901C-2024"));
            params.insert("ladder_length_mm".into(), json!(len));
            params.insert("ladder_width_mm".into(), json!(sei_l.width_mm));
            params.insert("standoff_mm".into(), json!(standoff));
            params.insert("rung_count".into(), json!(rung_count));
            params.insert("with_cage".into(), json!(with_cage));
            params.insert("mass_kg".into(), json!((mass_kg * 10.0).round() / 10.0));
            let cage_tag = if with_cage { " (含Ø700护笼)" } else { "" };
            (cname, bname, format!("GB 4053.1-2009 / SEI D-CV510901C-2024 L={len:.0}mm{cage_tag}"))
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
