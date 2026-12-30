//! 立式容器支座五件套 —— `insert-vertical-support`（Phase 3 拆分子模块）：
//! - `ear_lug`：耳式支座（NB/T 47065.3-2018）
//! - `skirt`：裙式支座（NB/T 47041-2014）
//! - `leg`：腿式支座（NB/T 47065.2-2018）
//! - `bracket`：支承式支座（NB/T 47065.4-2018）
//! - `rigid_ring`：刚性环支座（NB/T 47065.5-2018）

mod bracket;
mod ear_lug;
mod helpers;
mod leg;
mod rigid_ring;
mod skirt;

use crate::catalog;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::schema::Attachment;
use crate::store::{self, cmd};
use crate::topology::{self, Slot};
use serde::Deserialize;
use serde_json::{json, Map, Value};

#[derive(Debug, Deserialize)]
pub(super) struct VerticalSupportInput {
    pub parent_id: String,
    pub support_type: String,
    #[serde(default)]
    pub ear_model: Option<String>,
    #[serde(default)]
    pub count: Option<u32>,
    #[serde(default)]
    pub start_angle_deg: Option<f64>,
    #[serde(default)]
    pub axial_pos_mm: Option<f64>,
    #[serde(default)]
    pub axial_ref: Option<String>,
    #[serde(default)]
    pub skirt_length_mm: Option<f64>,
    #[serde(default)]
    pub skirt_thickness_mm: Option<f64>,
    #[serde(default)]
    pub base_ring_width_mm: Option<f64>,
    #[serde(default)]
    pub base_ring_thickness_mm: Option<f64>,
    #[serde(default)]
    pub anchor_bolt_count: Option<u32>,
    #[serde(default)]
    pub direction: Option<String>,
    #[serde(default)]
    pub with_access_hole: Option<bool>,
    #[serde(default)]
    pub leg_type: Option<String>,
    #[serde(default)]
    pub leg_od_mm: Option<f64>,
    #[serde(default)]
    pub leg_length_mm: Option<f64>,
    #[serde(default)]
    pub bracket_model: Option<String>,
    #[serde(default)]
    pub ring_series: Option<String>,
    #[serde(default)]
    pub material: Option<String>,
    #[serde(default)]
    pub if_revision: Option<u64>,
}

pub(super) struct VerticalSupportCtx<'a> {
    pub input: &'a VerticalSupportInput,
    pub id: &'a str,
    pub slot: &'a Slot,
    pub di: f64,
    pub t_shell: f64,
    pub r_out: f64,
    pub x_abs: f64,
    /// 裙座对接侧紧邻封头的直边高度（mm），无紧邻曲面封头时为 0
    pub adjacent_head_h2_mm: f64,
    pub preview: bool,
}

pub fn insert(raw: &Value) -> Result<Value, PluginError> {
    let input: VerticalSupportInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;

    let stype = input.support_type.trim().to_ascii_lowercase();
    if !matches!(
        stype.as_str(),
        "ear_lug" | "skirt" | "leg" | "bracket" | "rigid_ring"
    ) {
        return Err(invalid(
            "support_type",
            "立式支座类型只能是 ear_lug（耳座）/ skirt（裙座）/ leg（支腿）/ bracket（支承式支座）/ rigid_ring（刚性环支座）",
        ));
    }

    let mut doc = store::open(input.if_revision)?;
    let (slot, di, t_shell, adjacent_head_h2_mm) = {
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
                "立式支座当前只支持挂在筒节（shell）上",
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
        let sk_dir = input
            .direction
            .as_deref()
            .unwrap_or("-X")
            .to_ascii_uppercase();
        let target_seam = if sk_dir == "+X" {
            slot.end_mm()
        } else {
            slot.start_mm
        };
        // 查找紧贴裙座接缝端的曲面封头直边高度 h2，消除裙座顶缘与封头直边的共面 Z-fighting
        let adj_h2 = assembly
            .main_components
            .iter()
            .filter(|mc| {
                matches!(
                    mc.kind.as_str(),
                    "elliptical_head" | "spherical_head" | "dished_head"
                )
            })
            .filter_map(|mc| {
                let s = slots.iter().find(|sl| sl.id == mc.id)?;
                let seam_match = if sk_dir == "+X" {
                    (s.start_mm - target_seam).abs() < 1.0
                } else {
                    (s.end_mm() - target_seam).abs() < 1.0
                };
                if seam_match {
                    mc.params.get("straight_flange_mm").and_then(Value::as_f64)
                } else {
                    None
                }
            })
            .next()
            .unwrap_or(0.0);
        (slot, di, t, adj_h2)
    };

    let r_out = di / 2.0 + t_shell;
    let grade = input.material.as_deref().unwrap_or("Q235B");
    let host_material = catalog::host_material(grade)?;
    let axial_ref = input.axial_ref.as_deref().unwrap_or("left_tl").to_string();
    let axial_pos = input.axial_pos_mm.unwrap_or(slot.length_mm * 0.5);
    let x_abs = if axial_ref == "right_tl" {
        slot.end_mm() - axial_pos
    } else {
        slot.start_mm + axial_pos
    };
    let preview = store::is_preview();

    let id = doc.next_id(&stype);
    let mut params = Map::new();
    params.insert("support_type".into(), json!(stype));
    params.insert("axial_ref".into(), json!(axial_ref));
    params.insert("axial_pos_mm".into(), json!(axial_pos));
    params.insert("abs_x_mm".into(), json!(x_abs));
    params.insert("shell_od_mm".into(), json!(2.0 * r_out));
    params.insert("material".into(), json!(grade));

    let ctx = VerticalSupportCtx {
        input: &input,
        id: &id,
        slot: &slot,
        di,
        t_shell,
        r_out,
        x_abs,
        adjacent_head_h2_mm,
        preview,
    };

    let (comp_name, body, extra_bodies, summary_spec) = match stype.as_str() {
        "ear_lug" => ear_lug::build_ear_lug(&ctx, &mut params)?,
        "skirt" => skirt::build_skirt(&ctx, &mut params)?,
        "leg" => leg::build_leg(&ctx, &mut params)?,
        "bracket" => bracket::build_bracket(&ctx, &mut params)?,
        "rigid_ring" => rigid_ring::build_rigid_ring(&ctx, &mut params)?,
        _ => unreachable!(),
    };

    if !preview {
        let mut all_bodies = Vec::with_capacity(1 + extra_bodies.len());
        all_bodies.push(body.clone());
        all_bodies.extend(extra_bodies);
        cmd(
            "material.assign",
            json!({ "bodies": all_bodies, "material": host_material }),
        )?;
    }

    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));

    doc.assembly_mut().attachments.push(Attachment {
        id: id.clone(),
        kind: "vertical_support".into(),
        parent_id: Some(input.parent_id.clone()),
        component: Some(comp_name.clone()),
        params,
        extra: Map::new(),
    });

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": "vertical_support",
        "support_type": stype,
        "id": id,
        "parent_id": input.parent_id,
        "component": comp_name,
        "body": body,
        "spec": summary_spec,
        "data_revision": revision,
    }))
}
