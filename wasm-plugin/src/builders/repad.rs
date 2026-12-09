//! 开孔补强圈（NB/T 11025-2022）—— `insert-repad`。
//!
//! 几何取舍：
//! - 补强圈是一条与筒节同轴的**环带**（内半径 = 父筒节外半径 Di/2+δn，外半径 +t_pad，
//!   轴向长度 = pad_width），不是平板；再用与管口同轴的圆盘去求交，得到贴合曲面的
//!   鞍形补强板，最后切掉管孔成为环形板。
//! - 宿主 0.52 的 `solid.combine` 显式支持 `intersect`（见 `CombineOperation` 枚举），
//!   因此直接用“求交”，无需退化为切除近似。
//! - 与 `insert-nozzle` 一致：补强圈是独立构件/实体，贴在父件外壁上，不合并父件材料。
//! - 适用性（§1.3/§1.4）为**硬拒绝**，不是警告：Cr-Mo 钢、极度/高度危害介质、
//!   疲劳设计、补强圈厚度 > 1.5×壳体厚度，任一命中即 `invalid`，且在建几何之前拦下。

use crate::catalog;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::core::cad_ops::create_component;
use crate::core::pipeline::radial_dir;
use crate::schema::{Attachment, Chamber};
use crate::store::{self, cmd};
use crate::topology;
use serde::Deserialize;
use serde_json::{json, Map, Value};

/// 判定 Cr-Mo 钢（低合金铬钼钢）：牌号里同时出现 Cr 与 Mo，且不是含 Ni 的奥氏体不锈钢。
/// 覆盖 12CrMo / 15CrMoR / 14Cr1MoR / 12Cr2Mo1R / 2.25Cr1Mo 等；
/// 022Cr17Ni12Mo2（316L）因含 Ni 被排除。
pub fn is_cr_mo_steel(grade: &str) -> bool {
    let g = grade
        .trim()
        .to_ascii_uppercase()
        .replace([' ', '-', '_'], "");
    if g.is_empty() {
        return false;
    }
    g.contains("CR") && g.contains("MO") && !g.contains("NI")
}

fn cr_mo_reason(grade: &str) -> String {
    format!(
        "NB/T 11025-2022 §1.3：Cr-Mo 钢（{grade}）容器不得采用补强圈补强；\
         请改用整体补强（厚壁接管/锻件）并按 GB/T 150.3-2024 另行计算"
    )
}

fn toxicity_blocks(v: Option<&str>) -> bool {
    let v = v.unwrap_or("").trim().to_ascii_lowercase();
    matches!(v.as_str(), "extreme" | "high") || v.contains("极度") || v.contains("高度")
}

fn chamber_label(c: &Chamber) -> &str {
    if c.name.trim().is_empty() {
        c.id.as_str()
    } else {
        c.name.as_str()
    }
}

/// 补强圈适用性门禁（纯函数，便于回归）。
///
/// 依据 NB/T 11025-2022 §1.3 / §1.4：
/// - Cr-Mo 钢制容器不适用；
/// - 盛装极度危害（extreme）或高度危害（high）介质的容器不适用；
/// - 疲劳设计（需做疲劳评定）的容器不适用；
/// - 补强圈厚度不得超过壳体名义厚度的 1.5 倍。
pub fn check_applicability(
    grade: &str,
    chambers: &[Chamber],
    fatigue: bool,
    t_pad: f64,
    t_shell: f64,
) -> Result<(), String> {
    if is_cr_mo_steel(grade) {
        return Err(cr_mo_reason(grade));
    }
    for c in chambers {
        if toxicity_blocks(c.toxicity_hazard.as_deref()) {
            return Err(format!(
                "NB/T 11025-2022 §1.4：腔室「{}」毒性危害程度为 {}，盛装极度/高度危害介质的容器\
                 不得采用补强圈补强",
                chamber_label(c),
                c.toxicity_hazard.as_deref().unwrap_or("").trim(),
            ));
        }
    }
    if fatigue {
        return Err(
            "NB/T 11025-2022 §1.4：疲劳设计（需按 JB 4732 做疲劳评定）的容器不得采用补强圈补强"
                .to_string(),
        );
    }
    if t_pad > 1.5 * t_shell + 1e-9 {
        return Err(format!(
            "补强圈厚度 {t_pad:.1} mm 超过壳体名义厚度 {t_shell:.1} mm 的 1.5 倍（{:.1} mm）；\
             NB/T 11025-2022 限定补强圈厚度不大于壳体厚度的 1.5 倍",
            1.5 * t_shell
        ));
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
struct RepadInput {
    parent_id: String,
    #[serde(default)]
    nozzle_tag: Option<String>,
    #[serde(default)]
    repad_od_mm: Option<f64>,
    #[serde(default)]
    pad_width_mm: Option<f64>,
    #[serde(default)]
    thickness_mm: Option<f64>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default = "yes")]
    with_signal_hole: bool,
    #[serde(default)]
    fatigue_design: bool,
    #[serde(default)]
    angle_deg: Option<f64>,
    #[serde(default)]
    axial_pos_mm: Option<f64>,
    #[serde(default)]
    axial_ref: Option<String>,
    #[serde(default)]
    if_revision: Option<u64>,
}

fn yes() -> bool {
    true
}

/// 父件的内径（与 `insert-shell` 的 ID/OD 基准一致）。
fn inner_diameter(params: &Map<String, Value>) -> Option<f64> {
    let d = params.get("diameter_mm")?.as_f64()?;
    let t = params.get("nominal_thickness_mm")?.as_f64()?;
    let basis = params
        .get("diameter_basis")
        .and_then(|v| v.as_str())
        .unwrap_or("ID");
    Some(if basis.eq_ignore_ascii_case("OD") {
        d - 2.0 * t
    } else {
        d
    })
}

fn param_str(params: &Map<String, Value>, key: &str) -> String {
    params
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string()
}

/// 已关联管口的关键参数（位置与通道直径都以管口为准）。
struct NozzleLink {
    tag: String,
    angle_deg: f64,
    axial_pos_mm: f64,
    axial_ref: String,
    pipe_od_mm: Option<f64>,
    dn: Option<f64>,
}

/// 开孔补强圈：在父筒节指定管口处生成曲面补强环板。
pub fn insert(raw: &Value) -> Result<Value, PluginError> {
    let input: RepadInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("input", format!("参数解析失败：{e}")))?;

    let mut doc = store::open(input.if_revision)?;

    // ---- 父件定位：只允许筒节 ----
    let (slot, di, t_shell, parent_grade) = {
        let assembly = doc.assembly().cloned().unwrap_or_default();
        let comp = assembly
            .main_components
            .iter()
            .find(|c| c.id == input.parent_id)
            .ok_or_else(|| invalid("parent_id", format!("找不到父主构件 {}", input.parent_id)))?;
        if comp.kind != "shell" {
            return Err(invalid(
                "parent_id",
                format!(
                    "补强圈只能挂在筒节上（父件 {} 的类型为 {}）",
                    comp.id, comp.kind
                ),
            ));
        }
        let di = inner_diameter(&comp.params).ok_or_else(|| {
            invalid(
                "parent_id",
                "父件缺少 diameter_mm / nominal_thickness_mm，无法定位补强圈",
            )
        })?;
        let t_shell = comp
            .params
            .get("nominal_thickness_mm")
            .and_then(|v| v.as_f64())
            .ok_or_else(|| invalid("parent_id", "父件缺少壁厚参数"))?;
        let grade = {
            let g = param_str(&comp.params, "material");
            if g.is_empty() {
                "Q345R".to_string()
            } else {
                g
            }
        };
        let slots =
            topology::layout(&assembly.main_components).map_err(|e| invalid("assembly", e))?;
        let slot = slots
            .iter()
            .find(|s| s.id == comp.id)
            .cloned()
            .ok_or_else(|| invalid("parent_id", "父件缺少串联槽位"))?;
        (slot, di, t_shell, grade)
    };

    // ---- 管口联动：给了 nozzle_tag 就以管口为准 ----
    let link = match input.nozzle_tag.as_deref().map(str::trim) {
        Some(tag) if !tag.is_empty() => {
            let assembly = doc.assembly().cloned().unwrap_or_default();
            let att = assembly
                .attachments
                .iter()
                .find(|a| a.kind == "nozzle_manhole" && param_str(&a.params, "tag") == tag)
                .ok_or_else(|| invalid("nozzle_tag", format!("找不到位号为 {tag} 的管口")))?;
            if att.parent_id.as_deref() != Some(input.parent_id.as_str()) {
                return Err(invalid(
                    "nozzle_tag",
                    format!(
                        "管口 {tag} 挂在 {} 上，与 parent_id {} 不一致",
                        att.parent_id.as_deref().unwrap_or(""),
                        input.parent_id
                    ),
                ));
            }
            let num = |k: &str| att.params.get(k).and_then(|v| v.as_f64());
            Some(NozzleLink {
                tag: tag.to_string(),
                angle_deg: num("angle_deg").unwrap_or(0.0),
                axial_pos_mm: num("axial_pos_mm")
                    .ok_or_else(|| invalid("nozzle_tag", "管口缺少轴向位置，无法定位补强圈"))?,
                axial_ref: {
                    let r = param_str(&att.params, "axial_ref");
                    if r.is_empty() {
                        "left_tl".to_string()
                    } else {
                        r
                    }
                },
                pipe_od_mm: num("pipe_od_mm"),
                dn: num("dn"),
            })
        }
        _ => None,
    };

    let angle_deg = link
        .as_ref()
        .map(|l| l.angle_deg)
        .or(input.angle_deg)
        .unwrap_or(0.0);
    if !(0.0..360.0).contains(&angle_deg) {
        return Err(invalid("angle_deg", "方位角需在 0° ~ 360° 之间"));
    }
    let axial_ref = link
        .as_ref()
        .map(|l| l.axial_ref.clone())
        .or_else(|| input.axial_ref.clone())
        .unwrap_or_else(|| "left_tl".to_string());
    if axial_ref != "left_tl" && axial_ref != "right_tl" {
        return Err(invalid("axial_ref", "轴向基准只能是 left_tl 或 right_tl"));
    }
    let axial_pos_mm = link
        .as_ref()
        .map(|l| l.axial_pos_mm)
        .or(input.axial_pos_mm)
        .unwrap_or(slot.length_mm / 2.0);
    if axial_pos_mm < 0.0 || axial_pos_mm > slot.length_mm {
        return Err(invalid(
            "axial_pos_mm",
            format!("轴向位置需在父筒节 0 ~ {:.1} mm 范围内", slot.length_mm),
        ));
    }
    // 与 `topology::attachment_x` 同一约定：right_tl 从右切线往回量。
    let x_abs = if axial_ref == "right_tl" {
        slot.end_mm() - axial_pos_mm
    } else {
        slot.start_mm + axial_pos_mm
    };

    // ---- 尺寸：优先查 NB/T 11025-2022 标准 D2 表，未命中时按公式推算 ----
    let pipe_od = link.as_ref().and_then(|l| l.pipe_od_mm);
    let std_d2 = link
        .as_ref()
        .and_then(|l| l.dn)
        .and_then(catalog::repad_standard_od);
    let provisional_od = pipe_od.map(|p| p + 2.0 * (1.5 * t_shell).max(50.0));
    let (repad_od_mm, od_source) = match input.repad_od_mm {
        Some(v) => (v, "user"),
        None => match std_d2 {
            Some(d2) => (d2, "nb_t_11025_2022"),
            None => (
                provisional_od.ok_or_else(|| {
                    invalid(
                        "repad_od_mm",
                        "未关联管口（nozzle_tag）时无法推算补强圈外径，请显式填写 repad_od_mm",
                    )
                })?,
                "provisional",
            ),
        },
    };
    let (pad_width_mm, width_given) = match input.pad_width_mm {
        Some(v) => (v, true),
        None => (repad_od_mm, false),
    };
    let size_basis = if od_source == "user" && width_given {
        "user"
    } else if od_source == "nb_t_11025_2022" {
        "nb_t_11025_2022"
    } else {
        "provisional"
    };
    let thickness_mm = input.thickness_mm.unwrap_or(t_shell);

    if !(20.0..=5000.0).contains(&repad_od_mm) {
        return Err(invalid("repad_od_mm", "补强圈外径需在 20 ~ 5000 mm 之间"));
    }
    if !(10.0..=5000.0).contains(&pad_width_mm) {
        return Err(invalid(
            "pad_width_mm",
            "补强圈轴向长度需在 10 ~ 5000 mm 之间",
        ));
    }
    if !(2.0..=200.0).contains(&thickness_mm) {
        return Err(invalid("thickness_mm", "补强圈厚度需在 2 ~ 200 mm 之间"));
    }
    if let Some(od_pipe) = pipe_od {
        if repad_od_mm / 2.0 - od_pipe / 2.0 < 10.0 {
            return Err(invalid(
                "repad_od_mm",
                format!(
                    "补强圈外径 {repad_od_mm:.1} mm 相对管孔 Ø{od_pipe:.1} 太小，环形宽度不足 10 mm"
                ),
            ));
        }
    }
    // 补强圈必须整体落在父筒节轴向范围内，否则多出的部分悬在切线外。
    let half = pad_width_mm / 2.0;
    if axial_pos_mm - half < -1e-9 || axial_pos_mm + half > slot.length_mm + 1e-9 {
        return Err(invalid(
            "pad_width_mm",
            format!(
                "补强圈轴向范围 {:.1} ~ {:.1} mm 超出父筒节 0 ~ {:.1} mm；请减小 pad_width_mm 或调整轴向位置",
                axial_pos_mm - half,
                axial_pos_mm + half,
                slot.length_mm
            ),
        ));
    }

    // ---- 适用性硬门禁（建几何之前）----
    let grade = input
        .material
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| parent_grade.clone());
    let chambers = doc.tech_spec.chambers.clone();
    let field = if is_cr_mo_steel(&grade) {
        "material"
    } else if chambers
        .iter()
        .any(|c| toxicity_blocks(c.toxicity_hazard.as_deref()))
    {
        "parent_id"
    } else if input.fatigue_design {
        "fatigue_design"
    } else {
        "thickness_mm"
    };
    check_applicability(
        &grade,
        &chambers,
        input.fatigue_design,
        thickness_mm,
        t_shell,
    )
    .map_err(|msg| invalid(field, msg))?;
    if is_cr_mo_steel(&parent_grade) {
        return Err(invalid(
            "parent_id",
            format!(
                "父件 {} 的材质为 Cr-Mo 钢（{}）；{}",
                input.parent_id,
                parent_grade,
                cr_mo_reason(&parent_grade)
            ),
        ));
    }
    let host_material = catalog::host_material(&grade)?;

    // ---- 几何：同轴环带 ∩ 管口同轴圆盘 − 管孔 ----
    let id = doc.next_id("repad");
    control::progress(
        0.15,
        &format!("创建补强圈 {id}：Ø{repad_od_mm:.0} × δ{thickness_mm:.0}"),
    );
    let (_, comp_name, body) = create_component(&format!("REPAD_{id}"))?;

    let r_shell = di / 2.0 + t_shell; // 父筒节外半径：补强圈贴在此外壁上
    let r_out = r_shell + thickness_mm;
    let x0 = x_abs - half;
    let d = radial_dir(angle_deg);
    let surface = [x_abs, d[1] * r_shell, d[2] * r_shell];
    let r_pad_half = (repad_od_mm * 0.5).min(r_shell * 0.99);
    let sagitta = r_shell - (r_shell * r_shell - r_pad_half * r_pad_half).max(0.0).sqrt();
    let disc_h = 2.0 * (thickness_mm + sagitta + 30.0) + 80.0;
    let at = |along: f64| {
        [
            surface[0] - d[0] * along,
            surface[1] - d[1] * along,
            surface[2] - d[2] * along,
        ]
    };

    // 环带外筒（母线沿 +X，与筒节同轴）
    let preview = store::is_preview();
    if preview {
        // 实时预览模式：仅绘制包络圆盘并跳过切孔/赋材/落盘，300ms 拖参不阻塞
        cmd(
            "solid.cylinder",
            json!({
                "radius": repad_od_mm / 2.0,
                "height": thickness_mm + 2.0,
                "base": at(1.0),
                "axis": d,
                "operation": "new",
                "body_name": body,
            }),
        )?;
    } else {
        cmd(
            "solid.cylinder",
            json!({
                "radius": r_out,
                "height": pad_width_mm,
                "base": [x0, 0.0, 0.0],
                "axis": [1.0, 0.0, 0.0],
                "operation": "new",
                "body_name": body,
            }),
        )?;
        // 内腔切除 → 得到内半径 = 父件外半径的环带
        cmd(
            "solid.cylinder",
            json!({
                "radius": r_shell,
                "height": pad_width_mm + 20.0,
                "base": [x0 - 10.0, 0.0, 0.0],
                "axis": [1.0, 0.0, 0.0],
                "operation": "cut",
                "targets": [body],
            }),
        )?;
        // 与管口同轴的圆盘（工具体），足够厚以横穿壳体
        let disc = format!("{body}_disc");
        cmd(
            "solid.cylinder",
            json!({
                "radius": repad_od_mm / 2.0,
                "height": disc_h,
                "base": at(disc_h / 2.0),
                "axis": d,
                "operation": "new",
                "body_name": disc,
            }),
        )?;
        // 求交：环带 ∩ 圆盘 = 贴合曲面的补强板（宿主支持 intersect，不做切除近似）
        control::progress(0.6, "环带 ∩ 管口圆盘");
        cmd(
            "solid.combine",
            json!({
                "target": body,
                "tools": [disc],
                "operation": "intersect",
                "keep_tools": false,
            }),
        )?;
        // 切管孔：半径取联动管口的外半径，得到环形补强板
        if let Some(od_pipe) = pipe_od {
            cmd(
                "solid.cylinder",
                json!({
                    "radius": od_pipe / 2.0,
                    "height": disc_h + 100.0,
                    "base": at((disc_h + 100.0) / 2.0),
                    "axis": d,
                    "operation": "cut",
                    "targets": [body],
                }),
            )?;
        }
        // NB/T 11025-2022 补强圈 M10-7H 检漏信号孔（径向贯穿补强板环带中径处）
        if input.with_signal_hole {
            let r_inner_est = pipe_od.unwrap_or(repad_od_mm * 0.45) * 0.5;
            let r_sig_off = (r_inner_est + repad_od_mm * 0.5) * 0.5;
            let sig_x = x_abs + r_sig_off.min(pad_width_mm * 0.45);
            cmd(
                "solid.cylinder",
                json!({
                    "radius": 5.0,
                    "height": thickness_mm + 40.0,
                    "base": [
                        sig_x,
                        d[1] * (r_shell - 15.0),
                        d[2] * (r_shell - 15.0),
                    ],
                    "axis": d,
                    "operation": "cut",
                    "targets": [body],
                }),
            )?;
        }
        cmd(
            "material.assign",
            json!({ "bodies": [body], "material": host_material }),
        )?;
    }
    let measured_mass_kg = if !preview {
        cmd("inspect.measure", json!({ "bodies": [body] }))
            .ok()
            .and_then(|m| m["bodies"][0]["mass_g"].as_f64())
            .map(|g| g / 1000.0)
    } else {
        None
    };

    let representation = {
        let mut s = format!(
            "曲面环带：与筒节同轴 R{:.1}→R{:.1}（内=父件外半径 {:.1}），轴向 L{:.1}；\
             ∩ 管口同轴圆盘 Ø{:.1}（solid.combine intersect）",
            r_shell, r_out, r_shell, pad_width_mm, repad_od_mm
        );
        match pipe_od {
            Some(od_pipe) => s.push_str(&format!("；− 管孔 Ø{od_pipe:.1}")),
            None => s.push_str("；未关联管口，未切管孔"),
        }
        if input.with_signal_hole {
            s.push_str("；− M10-7H 检漏信号孔");
        }
        s
    };

    let mut params = Map::new();
    params.insert(
        "nozzle_tag".into(),
        json!(link.as_ref().map(|l| l.tag.clone())),
    );
    params.insert("angle_deg".into(), json!(angle_deg));
    params.insert("axial_pos_mm".into(), json!(axial_pos_mm));
    params.insert("axial_ref".into(), json!(axial_ref));
    params.insert("repad_od_mm".into(), json!(repad_od_mm));
    if let Some(od_pipe) = pipe_od {
        params.insert("pipe_od_mm".into(), json!(od_pipe));
    }
    if let Some(m_kg) = measured_mass_kg {
        params.insert("geometry_mass_kg".into(), json!(m_kg));
    }
    params.insert("pad_width_mm".into(), json!(pad_width_mm));
    params.insert("thickness_mm".into(), json!(thickness_mm));
    params.insert("material".into(), json!(grade));
    params.insert("standard".into(), json!("NB/T 11025-2022"));
    params.insert("with_signal_hole".into(), json!(input.with_signal_hole));
    params.insert("fatigue_design".into(), json!(input.fatigue_design));
    params.insert("body".into(), json!(body));
    params.insert("component_name".into(), json!(comp_name));
    params.insert("abs_x_mm".into(), json!(x_abs));
    params.insert("size_basis".into(), json!(size_basis));
    params.insert("representation".into(), json!(representation));

    doc.assembly_mut().attachments.push(Attachment {
        id: id.clone(),
        kind: "repad".into(),
        parent_id: Some(input.parent_id.clone()),
        component: Some(comp_name.clone()),
        params,
        extra: Map::new(),
    });

    let mut notes: Vec<String> = Vec::new();
    if size_basis == "provisional" {
        notes.push(
            "外径/宽度为暂定值（OD = 管口外径 + 2×max(50, 1.5δn)，宽 = OD），\
             NB/T 11025-2022 D1/D2 尺寸表未离线提供，接入后应替换"
                .to_string(),
        );
    }
    notes.push("几何为与筒节同轴的曲面环带 ∩ 管口同轴圆盘，非平面圆板".to_string());
    if pipe_od.is_none() {
        notes.push("未关联管口：未切管孔".to_string());
    }
    if input.with_signal_hole {
        notes.push("已按 NB/T 11025-2022 开制 Ø10（M10-7H）检漏信号孔".to_string());
    }
    let note = notes.join("；");

    let (revision, _) = store::commit_or_preview(&mut doc)?;
    Ok(json!({
        "ok": true,
        "preview": preview,
        "kind": "repad",
        "id": id,
        "parent_id": input.parent_id,
        "body": body,
        "x_mm": x_abs,
        "angle_deg": angle_deg,
        "representation": representation,
        "size_basis": size_basis,
        "data_revision": revision,
        "note": note,
    }))
}

#[cfg(test)]
mod tests {
    use super::{check_applicability, is_cr_mo_steel};
    use crate::schema::Chamber;
    use serde_json::Map;

    fn chamber(name: &str, toxicity: Option<&str>) -> Chamber {
        Chamber {
            id: "ch_1".into(),
            name: name.into(),
            vessel_category: String::new(),
            design_pressure_mpa: None,
            work_pressure_mpa: None,
            design_temp_c: None,
            medium: None,
            medium_group: None,
            toxicity_hazard: toxicity.map(str::to_string),
            corrosion_allowance_mm: None,
            weld_efficiency: None,
            ndt_method: None,
            ndt_ratio_pct: None,
            ndt_grade: None,
            pwht: None,
            test_medium: None,
            test_position: None,
            test_pressure_mpa: None,
            extra: Map::new(),
        }
    }

    #[test]
    fn carbon_steel_with_mild_medium_is_acceptable() {
        let ch = vec![chamber("壳程", Some("mild"))];
        assert!(check_applicability("Q345R", &ch, false, 14.0, 14.0).is_ok());
    }

    #[test]
    fn cr_mo_steel_is_rejected() {
        for grade in ["15CrMoR", "12Cr2Mo1R", "14Cr1MoR"] {
            let err = check_applicability(grade, &[], false, 14.0, 14.0).unwrap_err();
            assert!(err.contains("Cr-Mo"), "{grade} -> {err}");
            assert!(is_cr_mo_steel(grade));
        }
        // 奥氏体不锈钢含 Mo 但不是 Cr-Mo 钢
        assert!(!is_cr_mo_steel("022Cr17Ni12Mo2"));
        assert!(!is_cr_mo_steel("S30408"));
    }

    #[test]
    fn extreme_or_high_toxicity_is_rejected() {
        let high = vec![chamber("管程", Some("high"))];
        let err = check_applicability("S30408", &high, false, 10.0, 14.0).unwrap_err();
        assert!(err.contains("§1.4"), "{err}");
        let extreme = vec![chamber("极度危害腔", Some("extreme"))];
        assert!(check_applicability("S30408", &extreme, false, 10.0, 14.0).is_err());
        // moderate 不拦
        let moderate = vec![chamber("管程", Some("moderate"))];
        assert!(check_applicability("S30408", &moderate, false, 10.0, 14.0).is_ok());
    }

    #[test]
    fn fatigue_design_is_rejected() {
        let err = check_applicability("Q345R", &[], true, 14.0, 14.0).unwrap_err();
        assert!(err.contains("疲劳"), "{err}");
    }

    #[test]
    fn pad_thicker_than_one_and_a_half_times_shell_is_rejected() {
        assert!(check_applicability("Q345R", &[], false, 21.0, 14.0).is_ok());
        let err = check_applicability("Q345R", &[], false, 21.5, 14.0).unwrap_err();
        assert!(err.contains("1.5"), "{err}");
    }
}
