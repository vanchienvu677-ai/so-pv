//! 面板选中详情与原生表单跳转（`forms@0.1`）。

use super::tree::{attach_status, kind_label, live_component_names, main_status, spec_of};
use super::{text, PANEL_ID};
use crate::craft::plugin::types::PluginError;
use crate::craft::plugin::ui::{self, Datum};
use crate::schema::Document;
use crate::store;
use serde_json::json;

/// 将结构树中选中的行映射为其所属建模/特性表入口与预填参数，供 `forms@0.1` 打开原生表单。
pub fn form_target_for_row(
    doc: &Document,
    row_id: &str,
) -> Option<(&'static str, serde_json::Value)> {
    let a = doc.assembly()?;
    if row_id == a.id {
        let mut prefill = json!({
            "vessel_tag": doc.tech_spec.vessel_tag,
            "vessel_name": doc.tech_spec.vessel_name,
            "design_code": doc.tech_spec.design_code,
        });
        if let Some(ch) = doc.tech_spec.chambers.first() {
            if let Some(obj) = prefill.as_object_mut() {
                obj.insert("chamber_id".into(), json!(ch.id));
                obj.insert("chamber_name".into(), json!(ch.name));
                if let Some(p) = ch.design_pressure_mpa {
                    obj.insert("design_pressure_mpa".into(), json!(p));
                }
                if let Some(t) = ch.design_temp_c {
                    obj.insert("design_temp_c".into(), json!(t));
                }
            }
        }
        return Some(("pv-tech-spec", prefill));
    }
    if let Some(c) = a.main_components.iter().find(|c| c.id == row_id) {
        let (entry, head_type) = match c.kind.as_str() {
            "shell" => ("insert-shell", None),
            "elliptical_head" => ("insert-head", Some("elliptical")),
            "cone" => ("insert-cone", None),
            "spherical_head" => ("insert-head", Some("spherical")),
            "flat_head" => ("insert-head", Some("flat")),
            "dished_head" => ("insert-head", Some("dished")),
            _ => return None,
        };
        let mut p = c.params.clone();
        if let Some(ht) = head_type {
            p.insert("head_type".to_string(), json!(ht));
        }
        p.insert("edit_id".to_string(), json!(c.id));
        p.insert("if_revision".to_string(), json!(doc.data_revision));
        return Some((entry, serde_json::Value::Object(p)));
    }
    if let Some(t) = a.attachments.iter().find(|t| t.id == row_id) {
        let is_manhole = t
            .params
            .get("is_manhole")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let entry = match t.kind.as_str() {
            "nozzle_manhole" if is_manhole => "insert-manhole",
            "nozzle_manhole" => "insert-nozzle",
            "repad" => "insert-repad",
            "stiffener_ring" => "insert-stiffener",
            "saddle" | "vertical_support" => "insert-support",
            "heating_coil" => "insert-coil",
            "agitator" => "insert-agitator",
            "tube_bundle" => "insert-tube-bundle",
            "vessel_flange" => "insert-vessel-flange",
            "demister" | "impingement_plate" | "vortex_breaker" | "packing_support"
            | "insulation_ring" | "tray_support_ring" | "liquid_distributor"
            | "liquid_collector" | "lining" => "insert-internal",
            "lifting_lug" | "nameplate" | "earthing_lug" | "sight_glass" | "level_gauge"
            | "safety_valve" | "rupture_disc" | "breather_valve" | "flame_arrestor" | "elbow"
            | "tee" | "reducer" | "pipe_cap" | "spectacle_blind" | "steel_beam"
            | "platform" | "ladder" => "insert-accessory",
            _ => return None,
        };
        let mut p = t.params.clone();
        if t.kind == "saddle" {
            p.entry("support_type".to_string())
                .or_insert_with(|| json!("saddle"));
        }
        p.insert("edit_id".to_string(), json!(t.id));
        p.insert("if_revision".to_string(), json!(doc.data_revision));
        if t.kind == "nozzle_manhole" {
            let cut = t.params.get("opening").and_then(serde_json::Value::as_str) == Some("cut");
            p.insert("cut_opening".to_string(), json!(cut));
        }
        if let Some(ref pid) = t.parent_id {
            p.entry("parent_id".to_string())
                .or_insert_with(|| json!(pid));
        }
        return Some((entry, serde_json::Value::Object(p)));
    }
    None
}

/// 结构树选中一行后，把该构件的只读详情写进面板；`open_form=true` 时同步通过 `forms@0.1` 打开预填表单。
/// 将校核凭证行 ID 或未纳管行 ID 映射为对应动作表单入口。
fn form_target_for_receipt(doc: &Document, row_id: &str) -> Option<(&'static str, serde_json::Value)> {
    if let Some(comp_name) = row_id.strip_prefix("unmanaged:") {
        return Some((
            "pv-adopt",
            json!({
                "action": "confirm",
                "confirm_mode": "by_names_csv",
                "selected_components": comp_name,
            }),
        ));
    }
    match row_id {
        "r_topo" => Some(("pv-check", json!({ "kind": "selfcheck" }))),
        "r_interf" => Some(("pv-check", json!({ "kind": "interference" }))),
        "r_tsg21" | "r_strength" => doc
            .assembly()
            .and_then(|a| form_target_for_row(doc, &a.id))
            .or_else(|| Some(("pv-tech-spec", json!({})))),
        "r_mass" => None,
        _ => None,
    }
}

pub fn inspect_with_options(row_id: &str, open_form: bool) -> Result<(bool, bool), PluginError> {
    // 一次点击只读一次文档：详情与表单目标共用同一份 Snapshot。
    let snap = store::load()?;
    let doc = snap.document.as_ref();
    let found = inspect_with_doc(row_id, doc)?;
    if !found {
        return Ok((false, false));
    }
    let is_nozzle = doc.and_then(|d| d.assembly()).is_some_and(|a| {
        a.attachments
            .iter()
            .any(|t| t.id == row_id && t.kind == "nozzle_manhole")
    });
    if is_nozzle {
        if let Some(doc) = doc {
            let _ = super::set_nozzle_edit_fields(doc, row_id);
        }
        store::pref_set_str("panel_edit_row", row_id);
    }
    if !open_form {
        return Ok((true, false));
    }
    if let Some(doc) = doc {
        if let Some((entry, params)) = form_target_for_receipt(doc, row_id)
            .or_else(|| form_target_for_row(doc, row_id))
        {
            let opened = store::open_form(entry, &params)?;
            return Ok((true, opened));
        }
    }
    Ok((true, false))
}

fn inspect_with_doc(row_id: &str, document: Option<&Document>) -> Result<bool, PluginError> {
    let live = live_component_names();
    let mut data: Vec<Datum> = Vec::with_capacity(8);
    let mut found = false;

    if let Some(comp_name) = row_id.strip_prefix("unmanaged:") {
        found = true;
        push_detail(
            &mut data,
            comp_name,
            "外来未纳管构件",
            "—",
            "画布外部模型",
            "插件不移动/不删改；可在工具栏或 Ribbon 运行「识别收编 / 确认收编」一键纳管",
            "未纳管",
        );
    } else if let Some((title, action_hint)) = match row_id {
        "r_topo" => Some(("几何与拓扑校核", "点击打开「模型自检」排查孤儿或断链")),
        "r_interf" => Some(("干涉与规范筛查", "点击打开「干涉检查」查看净距与冲突明细")),
        "r_tsg21" => Some(("TSG 21-2016 容器划类", "点击打开「技术特性表」核定压力与类别")),
        "r_mass" => Some(("B-Rep 实测质量核对", "点击「刷新」同步宿主实体 B-Rep 实测质量")),
        "r_strength" => Some(("GB/T 150.3-2024 强度校核", "点击打开「技术特性表」核定设计压力与壁厚")),
        _ => None,
    } {
        found = true;
        let status_label = if row_id == "r_mass" {
            "手动刷新"
        } else {
            "可联动定位"
        };
        push_detail(&mut data, title, "校核凭证", row_id, "实时校核凭证", action_hint, status_label);
    } else if let Some(a) = document.and_then(|d| d.assembly()) {
        if row_id == a.id {
            found = true;
            let name = labelled(&a.id, &a.name);
            push_detail(
                &mut data,
                &name,
                "装配点",
                &format!(
                    "{} 件主构件 · {} 件附属件",
                    a.main_components.len(),
                    a.attachments.len()
                ),
                "—",
                "",
                "装配点",
            );
        } else if let Some(c) = a.main_components.iter().find(|c| c.id == row_id) {
            found = true;
            let name = labelled(&c.id, &c.component);
            push_detail(
                &mut data,
                &name,
                kind_label(&c.kind),
                &spec_of(&c.kind, &c.params),
                if a.name.is_empty() {
                    "装配点"
                } else {
                    a.name.as_str()
                },
                &params_summary(&c.params),
                main_status(c, live.as_ref()),
            );
        } else if let Some(t) = a.attachments.iter().find(|t| t.id == row_id) {
            found = true;
            let parent = t.parent_id.as_deref().unwrap_or("整机级（不挂靠主构件）");
            let name = labelled(&t.id, t.component.as_deref().unwrap_or(""));
            push_detail(
                &mut data,
                &name,
                kind_label(&t.kind),
                &spec_of(&t.kind, &t.params),
                parent,
                &params_summary(&t.params),
                attach_status(t, &a.main_components, live.as_ref()),
            );
        }
    }

    // pv-inspect 在清单中已声明为 effect: "edit"，可安全记忆当前选中构件，供「编辑当前选中构件参数」按钮复用。
    if found && !row_id.trim().is_empty() {
        store::pref_set_str("last_selected_row", row_id);
    }
    if !found {
        push_detail(
            &mut data,
            "未选中构件",
            "—",
            "—",
            "—",
            "",
            "点结构树中的一行查看详情",
        );
    }
    ui::set_data(PANEL_ID, &data)?;
    Ok(found)
}

/// 详情里的构件名：`行 ID · 组件名`，填 parent_id 时可以直接照抄前面的 ID。
pub(super) fn labelled(id: &str, name: &str) -> String {
    if name.is_empty() || name == id {
        id.to_string()
    } else {
        format!("{id} · {name}")
    }
}

fn push_detail(
    data: &mut Vec<Datum>,
    name: &str,
    kind: &str,
    spec: &str,
    parent: &str,
    params: &str,
    status: &str,
) {
    data.push(text("/detail/name".into(), name));
    data.push(text("/detail/kind".into(), kind));
    data.push(text("/detail/spec".into(), spec));
    data.push(text("/detail/parent".into(), parent));
    data.push(text("/detail/params".into(), params));
    data.push(text("/detail/status".into(), status));
}

fn param_key_label(key: &str) -> &str {
    match key {
        "diameter_basis" => "直径基准",
        "diameter_mm" => "直径",
        "large_diameter_mm" => "大端直径",
        "small_diameter_mm" => "小端直径",
        "nominal_thickness_mm" | "thickness_mm" => "壁厚",
        "min_formed_thickness_mm" => "最小成形厚",
        "straight_flange_mm" => "直边高",
        "length_mm" => "长度",
        "material" => "材质",
        "direction" => "朝向",
        "tag" => "位号",
        "dn" => "DN",
        "angle_deg" => "方位角",
        "axial_pos_mm" => "轴向位置",
        "abs_x_mm" => "X坐标",
        "projection_mm" => "外伸高",
        "pressure_rating" => "压力等级",
        "flange_standard" | "standard" => "标准",
        "saddle_type" => "鞍座型式",
        "support_type" => "支座型式",
        "tube_od_mm" => "换热管径",
        "tube_wall_mm" => "管壁厚",
        "actual_tube_count" => "管数",
        "heat_transfer_area_m2" => "换热面积",
        "baffle_count" => "折流板数",
        "total_mass_kg" | "mass_kg" => "质量",
        "platform_width_mm" => "平台宽度",
        "platform_arc_deg" => "平台包角",
        "platform_area_m2" => "平台面积",
        "ladder_length_mm" => "梯高",
        "rung_count" => "踏棍数",
        "with_cage" => "含护笼",
        "opening" => "开孔",
        "holder_height_mm" => "夹持器高",
        "elbow_radius_kind" => "弯头型式",
        "bend_radius_mm" => "弯曲半径",
        "wall_thickness_mm" => "壁厚",
        "small_dn" => "小端DN",
        "center_to_end_c_mm" => "中心距C",
        "length_h_mm" => "长度H",
        "length_e_mm" => "帽高E",
        "outer_d_mm" => "外径D",
        "inner_d_mm" => "通孔B",
        "center_dist_a_mm" => "中心距A",
        "thickness_t_mm" => "板厚t",
        "steel_category" => "型钢类别",
        "steel_designation" => "型钢型号",
        "beam_length_mm" => "型钢长度",
        "weight_kg_per_m" => "米重(kg/m)",
        "motor_model" => "电机型号",
        "motor_power_kw" => "电机功率(kW)",
        "reducer_model" => "减速机型号",
        "speed_rpm" => "转速(rpm)",
        "frame_model" => "机架型号",
        "seal_label" => "轴封型式",
        "impeller_label" => "桨叶型式",
        "impeller_diam_mm" => "桨径",
        "shaft_diam_mm" => "轴径",
        "end_kind" => "端部型式",
        "ref_end" | "axial_ref" => "轴向基准",
        "a_mm" => "距切线A",
        "wrap_angle_deg" => "包角",
        "center_height_mm" => "中心高H",
        "saddle_width_mm" => "支座宽b1",
        "base_width_mm" => "底板长l1",
        "base_plate_thickness_mm" => "底板厚δ1",
        "web_thickness_mm" => "腹板厚δ2",
        "arc_plate_thickness_mm" => "弧板厚",
        "with_wear_plate" => "带垫板",
        "wear_plate_thickness_mm" => "垫板厚δ4",
        "wear_width_mm" => "垫板宽b4",
        "wear_plate_wrap_angle_deg" => "垫板包角",
        "rib_count" => "筋板数",
        "rib_thickness_mm" => "筋板厚δ3",
        "rib_width_mm" => "筋底宽b2",
        "rib_bottom_width_mm" => "筋顶宽b3",
        "rib_len_mm" => "筋板净距l3",
        "bolt_hole_mm" => "螺栓孔径",
        "bolt_slot_len_mm" => "长圆孔长",
        "bolt_circle_mm" => "螺栓中心圆",
        "bolt_count" => "螺栓数",
        "bolt_dia_mm" => "螺栓直径",
        "bolt_len_mm" => "螺栓长度",
        "bolt_spec" => "螺栓规格",
        "allowable_load_kn" => "允许载荷(kN)",
        "handbook_weight_kg" => "手册单重(kg)",
        "model_key" => "标准型号",
        "standard_mark" => "标准标记",
        "shell_od_mm" => "筒体外径",
        "flange_type" => "法兰型式",
        "flange_od_mm" => "法兰外径",
        "flange_thickness_mm" => "法兰厚",
        "flange_rf_od_mm" | "rf_od_mm" => "突面直径",
        "cover_thickness_mm" => "盖板厚",
        "h1_mm" => "人孔高H1",
        "facing" => "密封面",
        "pipe_od_mm" => "接管外径",
        "pipe_thickness_mm" => "接管壁厚",
        "pipe_series" => "管子系列",
        "with_flange" => "配法兰",
        "with_blind" => "配盲板",
        "with_davit" => "带铰链/吊柱",
        "with_bolt_holes" => "含螺栓孔",
        "with_gusset" => "带筋板",
        "forged_neck" => "锻件接管",
        "projection_from" => "外伸基准",
        "inner_protrusion_mm" => "内伸长",
        "radial_offset_mm" => "偏心距",
        "abs_z_mm" => "Z标高",
        "elevation_mm" => "标高",
        "start_x_mm" => "起点X",
        "start_z_mm" => "起点Z",
        "flat_head_type" => "平盖型式",
        "cone_type" => "锥壳型式",
        "half_apex_angle_deg" => "半顶角",
        "knuckle_radius_large_mm" => "大端折边R",
        "knuckle_radius_small_mm" => "小端折边r",
        "crown_radius_mm" => "球冠半径",
        "knuckle_radius_mm" => "转角半径",
        "head_type" => "封头型式",
        "placement" => "布置方式",
        "coil_diameter_mm" => "盘管直径",
        "pitch_mm" => "螺距",
        "turns" => "圈数",
        "height_mm" => "高度",
        "ring_width_mm" => "环宽",
        "lining_material" => "衬里材料",
        "lining_layers" => "衬里层数",
        "load_ton" => "额定载荷(t)",
        "lug_style" => "吊耳型式",
        "lug_role" => "吊耳用途",
        "accessory_type" => "附件类型",
        "internal_type" => "内件类型",
        "anchor_bolt_count" => "地脚螺栓数",
        "axial_start_mm" => "轴向起点",
        "baffle_cut_pct" => "折流板切口(%)",
        "baffle_thickness_mm" => "折流板厚",
        "base_layer_thickness_mm" => "基层衬里厚",
        "base_ring_thickness_mm" => "底环厚",
        "base_ring_width_mm" => "底环宽",
        "bottom_clearance_mm" => "桨底间隙",
        "bracket_model" => "支承座型号",
        "bundle_name" => "管束名称",
        "center_distance_mm" => "中心距",
        "chunk_count" => "分段批数",
        "chunk_start" => "起始批次",
        "corner_fillet_r_mm" => "转角圆弧R",
        "corrosion_allowance_mm" => "腐蚀裕量",
        "count" => "数量",
        "cover_heads" => "包覆封头",
        "cover_nozzles" => "包覆管口",
        "cut_opening" => "同步开孔",
        "ear_model" => "耳座型号",
        "entry_bridge_mm" => "过渡舌板长",
        "exit_side" => "出口门洞侧",
        "fatigue_design" => "疲劳设计",
        "flange_pn_mpa" => "法兰公称压力(MPa)",
        "flange_width_mm" => "翼缘宽",
        "frame_type" => "机架型式",
        "grade" => "等级",
        "impeller_stages" => "桨叶层数",
        "impeller_type" => "桨叶型式",
        "insulation_thickness_mm" => "保温层厚",
        "is_tailing" => "溜尾吊耳",
        "layout_pattern" => "排管方式",
        "leg_length_mm" => "支腿长度",
        "leg_od_mm" => "支腿外径",
        "leg_type" => "支腿型式",
        "lining_length_mm" => "衬里长度",
        "longitudinal_seam_angle_deg" => "纵焊缝方位角",
        "lug_series" => "吊耳系列号",
        "max_rendered_tubes" => "渲染管数上限",
        "motor_series" => "电机系列",
        "neck_thickness_mm" => "颈部壁厚",
        "negative_tolerance_mm" => "负偏差",
        "nozzle_fillet_r_mm" => "翻边圆弧R",
        "nozzle_height_mm" => "接管高度",
        "nozzle_tag" => "关联管口位号",
        "open_end" => "敞口端",
        "pad_width_mm" => "垫板宽",
        "pair_symmetric" => "成对双鞍座",
        "parent_id" => "父构件ID",
        "pn_bar" => "公称压力(bar)",
        "pressure_mpa" => "公称压力(MPa)",
        "profile_type" => "截面型式",
        "reducer_series" => "减速机系列",
        "repad_od_mm" => "补强圈外径",
        "ring_series" => "刚性环系列",
        "seal_type" => "轴封型式",
        "shaft_length_mm" => "轴长",
        "shell_thickness_mm" => "壳体壁厚",
        "side" => "安装侧",
        "skirt_length_mm" => "裙座高",
        "skirt_thickness_mm" => "裙座壁厚",
        "stage" => "建造阶段",
        "standoff_mm" => "离壁间距",
        "start_angle_deg" => "起始方位角",
        "straight_flange_large_mm" => "大端直边h1",
        "straight_flange_small_mm" => "小端直边h2",
        "tube_passes" => "管程数",
        "tube_pitch_mm" => "管心距",
        "tube_projection_mm" => "伸出管板长",
        "tubesheet_style" => "管板型式",
        "tubesheet_thickness_mm" => "管板厚",
        "use_standard_table" => "按国标查表",
        "web_height_mm" => "腹板高",
        "with_access_hole" => "带检查孔SM",
        "with_signal_hole" => "带检漏孔",
        "with_vent_hole" => "带通气孔",
        _ => key,
    }
}

fn enum_value_label(val: &str) -> &str {
    match val {
        "fixed" => "固定端",
        "sliding" => "滑动端",
        "left_tl" => "左切线",
        "right_tl" => "右切线",
        "cut" => "已开孔",
        "pending" => "开孔待补",
        "none" => "未开孔",
        "welded" => "焊接平盖",
        "flanged" => "翻边平盖",
        "bolted_blind" => "螺栓盲板",
        "internal" => "内盘管",
        "external" => "外盘管",
        "flange_face" => "至法兰密封面",
        "shell_od" => "至壳体外壁",
        "horizontal" => "卧式",
        "vertical" => "立式",
        _ => val,
    }
}

/// 参数一栏的紧凑摘要：`中文名=值` 用顿号连接，最多 12 项、240 字。
fn params_summary(params: &serde_json::Map<String, serde_json::Value>) -> String {
    let mut parts = Vec::new();
    for (key, value) in params {
        if value.is_null()
            || matches!(
                key.as_str(),
                "body"
                    | "sub_bodies"
                    | "component_name"
                    | "opening_feature"
                    | "elevation_auto"
                    | "elevation_datum"
                    | "wear_plate"
                    | "standard_ref"
                    | "representation"
                    | "bent"
                    | "dirty"
                    | "geometry_mass_kg"
            )
        {
            continue;
        }
        let rendered = match value {
            serde_json::Value::String(s) => enum_value_label(s).to_string(),
            serde_json::Value::Bool(true) => "是".to_string(),
            serde_json::Value::Bool(false) => "否".to_string(),
            serde_json::Value::Number(n) => n
                .as_f64()
                .map(|v| {
                    let s = format!("{v:.3}");
                    s.trim_end_matches('0').trim_end_matches('.').to_string()
                })
                .unwrap_or_else(|| n.to_string()),
            other => other.to_string(),
        };
        parts.push(format!("{}={rendered}", param_key_label(key)));
        if parts.len() >= 12 {
            break;
        }
    }
    let joined = parts.join("、");
    if joined.chars().count() > 240 {
        let mut cut: String = joined.chars().take(240).collect();
        cut.push('…');
        cut
    } else {
        joined
    }
}
