//! 通用必配标准附件 —— `insert-accessory`（Phase 3 拆分子模块）：
//! - `lifting_lug`：吊耳（HG/T 21574-2018 SP/HP/TPB/AX）
//! - `instrument`：铭牌及支架（TSG 21-2016）、带颈视镜（NB/T 47017-2011）、液位计（HG/T 21588~21590/21584）、接地板（HG/T 20675-1990）
//! - `safety`：弹簧安全阀（GB/T 12243-2021）、爆破片安全装置（GB/T 567.1-2012）、呼吸阀（SY/T 0511.1-2010）、阻火器（GB 5908-2024）、钢制 90° 对焊弯头（GB/T 12459-2025）
//! - `fittings_steel`：等径三通 / 同心异径管 / 对焊管帽（GB/T 12459-2025）、8字盲板（HG/T 21547-2016）、热轧型钢（GB/T 706-2016 / GB/T 11263-2017）
//! - `platform_ladder`：操作平台（GB 4053.3-2025）、钢直梯（GB 4053.1-2025）

mod fittings_steel;
mod helpers;
mod instrument;
mod lifting_lug;
mod platform_ladder;
mod safety;

use crate::catalog;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::core::pipeline::radial_dir;
use crate::parent_resolve::{head_outer_surface_x, resolve_axial_x, resolve_parent, ResolvedParent};
use crate::schema::Attachment;
use crate::store::{self, cmd};
use serde::Deserialize;
use serde_json::{json, Map, Value};

#[derive(Debug, Deserialize)]
pub(super) struct AccessoryInput {
    pub parent_id: String,
    pub accessory_type: String,
    #[serde(default)]
    pub lug_style: Option<String>,
    #[serde(default)]
    pub is_tailing: Option<bool>,
    #[serde(default)]
    pub load_ton: Option<f64>,
    /// 吊耳系列号（TPA/TPB-1~7、HP-1~6；15t 档 TPB-6/7、HP-5/6 显式选择）
    #[serde(default)]
    pub lug_series: Option<u32>,
    #[serde(default)]
    pub angle_deg: f64,
    #[serde(default)]
    pub axial_pos_mm: Option<f64>,
    #[serde(default)]
    pub axial_ref: Option<String>,
    #[serde(default)]
    pub standoff_mm: Option<f64>,
    #[serde(default)]
    pub dn: Option<f64>,
    #[serde(default)]
    pub center_distance_mm: Option<f64>,
    #[serde(default)]
    pub pn_bar: Option<u32>,
    #[serde(default)]
    pub pressure_rating: Option<String>,
    #[serde(default)]
    pub cut_opening: Option<bool>,
    #[serde(default)]
    pub elbow_radius_kind: Option<String>,
    #[serde(default)]
    pub pipe_series: Option<String>,
    #[serde(default)]
    pub wall_thickness_mm: Option<f64>,
    #[serde(default)]
    pub small_dn: Option<f64>,
    #[serde(default)]
    pub steel_designation: Option<String>,
    #[serde(default)]
    pub beam_length_mm: Option<f64>,
    #[serde(default)]
    pub platform_width_mm: Option<f64>,
    #[serde(default)]
    pub platform_arc_deg: Option<f64>,
    #[serde(default)]
    pub ladder_length_mm: Option<f64>,
    #[serde(default)]
    pub with_cage: Option<bool>,
    /// 扇形平台敞开出入口端（none / start / end / both，GB 4053.3-2025）
    #[serde(default)]
    pub open_end: Option<String>,
    /// 敞开出入口端沿切向延伸至直梯边的过渡舌板长度（mm）
    #[serde(default)]
    pub entry_bridge_mm: Option<f64>,
    /// 钢直梯出口朝向（front / left / right，GB 4053.1-2025；left/right 会在梯顶护笼对应侧留贯通门洞）
    #[serde(default)]
    pub exit_side: Option<String>,
    #[serde(default)]
    pub material: Option<String>,
    #[serde(default)]
    pub if_revision: Option<u64>,
}

pub(super) struct AccessoryCtx<'a> {
    pub input: &'a AccessoryInput,
    pub atype: &'a str,
    pub id: &'a str,
    pub parent: &'a ResolvedParent,
    pub is_head: bool,
    pub is_vertical: bool,
    pub design_pressure_mpa: Option<f64>,
    pub x_abs: f64,
    pub r_out: f64,
    pub d: [f64; 3],
    pub u: [f64; 3],
    pub v: [f64; 3],
    pub mount_base: [f64; 3],
    pub preview: bool,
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
            | "rupture_disc"
            | "breather_valve"
            | "flame_arrestor"
            | "elbow"
            | "tee"
            | "reducer"
            | "pipe_cap"
            | "spectacle_blind"
            | "steel_beam"
            | "platform"
            | "ladder"
    ) {
        return Err(invalid(
            "accessory_type",
            "附件类型仅支持 lifting_lug / nameplate / earthing_lug / sight_glass / level_gauge / safety_valve / rupture_disc / breather_valve / flame_arrestor / elbow / tee / reducer / pipe_cap / spectacle_blind / steel_beam / platform / ladder",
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
        // SP 侧壁吊耳默认按 HG/T 21574-2018 表 9.0.2 使弧形垫板顶缘严格平齐上封头切线
        let default_pos = if atype == "lifting_lug" && lug_style_early == "SP" {
            let load_t = input.load_ton.unwrap_or(5.0);
            let dims = crate::catalog::lifting_lug_dims_for_series(
                "SP",
                load_t,
                input.lug_series,
            );
            (parent.slot.length_mm - dims.pad_width_mm * 0.5).max(0.0)
        } else {
            parent.slot.length_mm * 0.5
        };
        let pos = input.axial_pos_mm.unwrap_or(default_pos);
        // 钢直梯若父筒节挂有 -X 方向裙座，允许起步位置下探至裙座底部
        let skirt_below_mm = if atype == "ladder" && axial_ref == "left_tl" {
            doc.assembly()
                .map(|a| {
                    a.attachments
                        .iter()
                        .filter(|att| {
                            att.kind == "vertical_support"
                                && att.parent_id.as_deref() == Some(input.parent_id.as_str())
                                && att
                                    .params
                                    .get("support_type")
                                    .and_then(Value::as_str)
                                    .map(|s| s.eq_ignore_ascii_case("skirt"))
                                    .unwrap_or(false)
                                && att
                                    .params
                                    .get("direction")
                                    .and_then(Value::as_str)
                                    .map(|s| s.eq_ignore_ascii_case("-X"))
                                    .unwrap_or(true)
                        })
                        .filter_map(|att| att.params.get("skirt_length_mm").and_then(Value::as_f64))
                        .fold(0.0_f64, f64::max)
                })
                .unwrap_or(0.0)
        } else {
            0.0
        };
        let x = if atype == "ladder" && skirt_below_mm > 0.0 && pos < 0.0 {
            if pos < -skirt_below_mm {
                return Err(invalid(
                    "axial_pos_mm",
                    format!("钢直梯起步位置不得低于裙座底部 -{skirt_below_mm:.0} mm"),
                ));
            }
            parent.slot.start_mm + pos
        } else {
            resolve_axial_x(&parent.slot, &axial_ref, pos, "父筒节")?
        };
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
        "platform" | "ladder" | "steel_beam" => "Q235B",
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

    let is_vertical = doc
        .assembly()
        .map(|a| a.orientation.eq_ignore_ascii_case("vertical"))
        .unwrap_or(false);
    let design_pressure_mpa = doc
        .tech_spec
        .chambers
        .first()
        .and_then(|ch| ch.design_pressure_mpa);
    let ctx = AccessoryCtx {
        input: &input,
        atype: &atype,
        id: &id,
        parent: &parent,
        is_head,
        is_vertical,
        design_pressure_mpa,
        x_abs,
        r_out,
        d,
        u,
        v,
        mount_base,
        preview,
    };

    let (comp_name, body, spec_str) = match atype.as_str() {
        "lifting_lug" => lifting_lug::build_lifting_lug(&ctx, &lug_style_early, &mut params)?,
        "nameplate" => instrument::build_nameplate(&ctx, &mut params)?,
        "sight_glass" => instrument::build_sight_glass(&ctx, &mut params)?,
        "level_gauge" => instrument::build_level_gauge(&ctx, &mut params)?,
        "earthing_lug" => instrument::build_earthing_lug(&ctx, &mut params)?,
        "safety_valve" => safety::build_safety_valve(&ctx, &mut params)?,
        "rupture_disc" => safety::build_rupture_disc(&ctx, &mut params)?,
        "breather_valve" | "flame_arrestor" => {
            safety::build_breather_or_arrestor(&ctx, &mut params)?
        }
        "elbow" => safety::build_elbow(&ctx, &mut params)?,
        "tee" => fittings_steel::build_tee(&ctx, &mut params)?,
        "reducer" => fittings_steel::build_reducer(&ctx, &mut params)?,
        "pipe_cap" => fittings_steel::build_pipe_cap(&ctx, &mut params)?,
        "spectacle_blind" => fittings_steel::build_spectacle_blind(&ctx, &mut params)?,
        "steel_beam" => fittings_steel::build_steel_beam(&ctx, &mut params)?,
        "platform" => platform_ladder::build_platform(&ctx, &mut params)?,
        "ladder" => platform_ladder::build_ladder(&ctx, &mut params)?,
        _ => unreachable!(),
    };

    if !preview {
        // 保护独立玻璃体（视镜玻璃/液位计玻璃），避免被统一金属材质赋值覆盖为钢材
        let protected_glass: Vec<String> = params
            .get("glass_body")
            .and_then(|v| {
                v.as_str()
                    .map(|s| vec![s.to_string()])
                    .or_else(|| {
                        v.as_array().map(|arr| {
                            arr.iter()
                                .filter_map(Value::as_str)
                                .map(str::to_string)
                                .collect()
                        })
                    })
            })
            .unwrap_or_default();
        let mut all_bodies = vec![body.clone()];
        if let Some(arr) = params.get("sub_bodies").and_then(Value::as_array) {
            for s in arr.iter().filter_map(Value::as_str) {
                if !s.is_empty()
                    && !protected_glass.iter().any(|g| g == s)
                    && !all_bodies.iter().any(|b| b == s)
                {
                    all_bodies.push(s.to_string());
                }
            }
        }
        cmd(
            "material.assign",
            json!({ "bodies": all_bodies, "material": host_material }),
        )?;
    }

    let cut_sg_opening = atype == "sight_glass"
        && input.cut_opening.unwrap_or(true)
        && !preview
        && parent.body.is_some();
    if cut_sg_opening {
        params.insert("opening".into(), json!("cut"));
    }

    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));

    doc.assembly_mut().attachments.push(Attachment {
        id: id.clone(),
        kind: atype.clone(),
        parent_id: Some(input.parent_id.clone()),
        component: Some(comp_name.clone()),
        params: params.clone(),
        extra: Map::new(),
    });

    let (mut revision, _) = store::commit_or_preview(&mut doc)?;

    // 视镜正式提交后切回父壳体组件执行真实观察孔布尔开孔
    if cut_sg_opening {
        if let Some(ref pbody) = parent.body {
            let cut_r = params
                .get("view_radius_mm")
                .and_then(Value::as_f64)
                .unwrap_or_else(|| input.dn.unwrap_or(80.0) * 0.42);
            let inward = (parent.thickness_mm + 80.0).min(parent.di_mm * 0.45).max(40.0);
            let outward = 60.0;
            let cut_feature = crate::reconcile::cut_parent_opening(
                &parent.component,
                Some(&comp_name),
                json!({
                    "radius": cut_r,
                    "height": inward + outward,
                    "base": [
                        mount_base[0] - d[0] * inward,
                        mount_base[1] - d[1] * inward,
                        mount_base[2] - d[2] * inward,
                    ],
                    "axis": d,
                    "operation": "cut",
                    "targets": [pbody],
                }),
            )?;
            if let Some(feature) = cut_feature {
                if let Some(att) = doc
                    .assembly_mut()
                    .attachments
                    .iter_mut()
                    .find(|att| att.id == id)
                {
                    att.params.insert("opening_feature".into(), json!(feature));
                    revision = store::save(&mut doc)?;
                }
            }
        }
    }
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
