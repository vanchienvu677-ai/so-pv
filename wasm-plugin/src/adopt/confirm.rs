//! 外来模型收编确认（`pv-adopt` confirm 动作）与位号/方位角归整。

use super::*;

#[derive(Debug, serde::Deserialize)]
pub(super) struct ConfirmItem {
    component: String,
    kind: String,
    #[serde(default)]
    params: Option<Map<String, Value>>,
}


#[derive(Debug, serde::Deserialize)]
pub(super) struct ConfirmInput {
    #[serde(default)]
    if_revision: Option<u64>,
    #[serde(default)]
    orientation: Option<String>,
    #[serde(default)]
    items: Option<Vec<ConfirmItem>>,
    /// 桌面端标量确认模式：`"all"`（一键收编全部候选）或 `"by_names_csv"`（按逗号分隔组件名收编）。
    #[serde(default)]
    confirm_mode: Option<String>,
    #[serde(default)]
    selected_components: Option<String>,
    #[serde(default)]
    default_material: Option<String>,
}


pub(super) const SUPPORTED_KINDS: &[&str] = &[
    "shell",
    "elliptical_head",
    "nozzle",
    "spherical_head",
    "flat_head",
];


pub fn confirm(raw: &Value) -> Result<Value, crate::craft::plugin::types::PluginError> {
    let input: ConfirmInput = serde_json::from_value(raw.clone())
        .map_err(|e| invalid("items", format!("确认清单格式错误：{e}")))?;

    let items: Vec<ConfirmItem> = match input.items {
        Some(list) if !list.is_empty() => list,
        _ => {
            let mode = input
                .confirm_mode
                .as_deref()
                .unwrap_or("all")
                .trim()
                .to_ascii_lowercase();
            let filter_names: HashSet<String> = input
                .selected_components
                .as_deref()
                .unwrap_or("")
                .split([',', '，', ';', '；', '\n'])
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            if mode == "by_names_csv" && filter_names.is_empty() {
                return Err(invalid(
                    "selected_components",
                    "按组件名收编时请填写逗号分隔的组件名（可先运行「收编扫描」查看候选名）",
                ));
            }
            let scan_reply = scan()?;
            let default_mat = input
                .default_material
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Q345R")
                .to_string();
            let mut auto_items = Vec::new();
            if let Some(cands) = scan_reply.get("candidates").and_then(Value::as_array) {
                for cand in cands {
                    let Some(comp) = cand.get("component").and_then(Value::as_str) else {
                        continue;
                    };
                    let Some(kind) = cand.get("kind").and_then(Value::as_str) else {
                        continue;
                    };
                    if !SUPPORTED_KINDS.contains(&kind) {
                        continue;
                    }
                    if mode == "by_names_csv" && !filter_names.contains(comp) {
                        continue;
                    }
                    let mut overrides = Map::new();
                    overrides.insert("material".into(), json!(default_mat));
                    auto_items.push(ConfirmItem {
                        component: comp.to_string(),
                        kind: kind.to_string(),
                        params: Some(overrides),
                    });
                }
            }
            if auto_items.is_empty() {
                return Err(invalid(
                    "items",
                    "未找到可收编的候选构件；请先在设计中建好实体或核对所选组件名",
                ));
            }
            auto_items
        }
    };

    for item in &items {
        if !SUPPORTED_KINDS.contains(&item.kind.as_str()) {
            return Err(invalid(
                "items.kind",
                format!(
                    "暂不支持收编为 {}；本版本支持 {}",
                    item.kind,
                    SUPPORTED_KINDS.join("/")
                ),
            ));
        }
    }

    let mut doc = store::open(input.if_revision)?;
    if let Some(orientation) = &input.orientation {
        if orientation != "horizontal" && orientation != "vertical" {
            return Err(invalid(
                "orientation",
                "orientation 只能是 horizontal 或 vertical",
            ));
        }
        doc.assembly_mut().orientation = orientation.clone();
    }

    let live_all = live_components()?;
    let live: HashMap<&str, &LiveComp> = live_all.iter().map(|c| (c.name.as_str(), c)).collect();
    let (_, managed_bodies) = managed_ids(&doc);

    // 重新识别（确认阶段拿最新几何），应用人工覆盖。
    struct Resolved {
        comp_name: String,
        body: String,
        kind: String,
        params: Map<String, Value>,
        center: [f64; 3],
    }
    let mut resolved: Vec<Resolved> = Vec::new();
    let mut already: Vec<Value> = Vec::new();
    let mut errors: Vec<Value> = Vec::new();

    let total_items = items.len().max(1) as f32;
    for (idx, item) in items.iter().enumerate() {
        check_cancelled()?;
        control::progress(
            0.5 * (idx as f32) / total_items,
            &format!("收编识别 {}", item.component),
        );
        let Some(comp) = live.get(item.component.as_str()) else {
            errors.push(json!({
                "component": item.component,
                "reason": "组件在当前设计中不存在（已被删除或重命名？）"
            }));
            continue;
        };
        let Some(body) = comp.bodies.first().cloned() else {
            errors.push(json!({ "component": item.component, "reason": "组件没有实体" }));
            continue;
        };
        if managed_bodies.contains(&body) {
            already.push(json!({ "component": item.component, "body": body }));
            continue;
        }
        let faces_reply = store::cmd("model.faces", json!({ "body": body }))?;
        let guess = classify(&faces_reply, None, &comp.name);
        let mut params = guess.as_ref().map(|g| g.params.clone()).unwrap_or_default();
        let center = guess.as_ref().map(|g| g.center).unwrap_or([0.0; 3]);
        if let Some(overrides) = &item.params {
            for (k, v) in overrides {
                params.insert(k.clone(), v.clone());
            }
        }
        // 必填参数把关：分类失败且人工也没给的，明确拒绝而不是猜。
        let required: &[&str] = match item.kind.as_str() {
            "shell" => &["diameter_mm", "nominal_thickness_mm", "length_mm"],
            "elliptical_head" => &["diameter_mm", "nominal_thickness_mm"],
            "spherical_head" => &["diameter_mm", "nominal_thickness_mm"],
            "flat_head" => &["diameter_mm", "thickness_mm"],
            _ => &[],
        };
        for key in required {
            if !params.contains_key(*key) {
                return Err(invalid(
                    "items.params",
                    format!(
                        "{} 收编为 {} 缺少必填参数 {}（几何识别失败且人工未提供）",
                        item.component, item.kind, key
                    ),
                ));
            }
        }
        params.insert("body".into(), json!(body));
        resolved.push(Resolved {
            comp_name: comp.name.clone(),
            body,
            kind: item.kind.clone(),
            params,
            center,
        });
    }

    // 主构件按串联轴排序（卧式按 X，立式按 Z），先落库，再对「全部受管主构件」
    // 统一算串联槽位（与 sync_layout 同一口径，已收编的旧主构件一并参与定位）。
    let vertical = doc
        .assembly()
        .map(|a| a.orientation.eq_ignore_ascii_case("vertical"))
        .unwrap_or(false);
    let axis_idx = if vertical { 2usize } else { 0usize };
    let mut mains: Vec<&Resolved> = resolved.iter().filter(|r| r.kind != "nozzle").collect();
    mains.sort_by(|a, b| {
        a.center[axis_idx]
            .partial_cmp(&b.center[axis_idx])
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut adopted: Vec<Value> = Vec::new();
    let start_key = if vertical { "start_z_mm" } else { "start_x_mm" };
    for r in &mains {
        let id = doc.next_id(prefix_for(&r.kind));
        let mut main_params = r.params.clone();
        if !main_params.contains_key(start_key) {
            if let Some(len) = topology::axial_length_mm(&r.kind, &main_params) {
                let approx_start = if r.kind == "shell" || r.kind == "flat_head" {
                    r.center[axis_idx] - len * 0.5
                } else {
                    r.center[axis_idx]
                };
                main_params.insert(start_key.into(), json!(approx_start));
            }
        }
        doc.assembly_mut().main_components.push(MainComponent {
            id: id.clone(),
            kind: r.kind.clone(),
            component: r.comp_name.clone(),
            params: main_params,
            extra: Map::new(),
        });
        adopted.push(json!({
            "id": id,
            "kind": r.kind,
            "component": r.comp_name,
        }));
    }

    // 全装配串联槽位（含既有受管件）：id → [start, end]。
    let slot_map: HashMap<String, (f64, f64)> = {
        let assembly = doc.assembly().cloned().unwrap_or_default();
        let slots = topology::layout(&assembly.main_components).map_err(|e| {
            invalid(
                "items",
                format!("收编清单无法与既有受管件串联成连续轴：{e}"),
            )
        })?;
        slots
            .into_iter()
            .map(|s| {
                let end = s.end_mm();
                (s.id, (s.start_mm, end))
            })
            .collect()
    };

    // 管口：按串联轴包含关系归属父件；方位角按朝向用插件自己的径向函数反查。
    // 卧式：axial_ref + axial_pos_mm（自切线）→ abs_x_mm；
    // 立式：elevation_datum(vessel_base) + elevation_mm（自底部基准量到中心线）→ abs_z_mm。
    for r in resolved.iter().filter(|r| r.kind == "nozzle") {
        check_cancelled()?;
        control::progress(0.8, &format!("归属收编管口 {}", r.comp_name));
        let parent = doc
            .assembly()
            .and_then(|a| {
                a.main_components.iter().find(|c| {
                    slot_map
                        .get(&c.id)
                        .map(|(s, e)| {
                            r.center[axis_idx] >= *s - 1.0 && r.center[axis_idx] <= *e + 1.0
                        })
                        .unwrap_or(false)
                })
            })
            .cloned();
        let Some(parent) = parent else {
            errors.push(json!({
                "component": r.comp_name,
                "reason": format!(
                    "管口{}位置 {:.0} 不在任何受管主构件范围内，未收编",
                    if vertical { "标高" } else { "轴向" },
                    r.center[axis_idx]
                )
            }));
            continue;
        };
        let mut axis_guess = nozzle_axis_of(&r.body)?;
        // 使用管口质心相对主轴线的径向矢量校准外指符号，防止反轴建模导致方位角偏差 180°。
        let outward = if vertical {
            [r.center[0], r.center[1], 0.0]
        } else {
            [0.0, r.center[1], r.center[2]]
        };
        if dot(&outward, &outward) > 1.0 && dot(&axis_guess, &outward) < 0.0 {
            axis_guess = [-axis_guess[0], -axis_guess[1], -axis_guess[2]];
        }
        let angle = if vertical {
            nearest_angle_vertical(&axis_guess)
        } else {
            nearest_angle(&axis_guess)
        };
        let tag = tag_from_name(&r.comp_name).unwrap_or_else(|| auto_tag(doc.assembly()));
        let mut params = r.params.clone();
        params.insert("tag".into(), json!(tag));
        params.insert("parent_id".into(), json!(parent.id));
        if vertical {
            let origin_z = doc.assembly().map(|a| a.origin_mm[2]).unwrap_or(0.0);
            params.insert("elevation_datum".into(), json!("vessel_base"));
            params.insert(
                "elevation_mm".into(),
                json!(((r.center[2] - origin_z) * 10.0).round() / 10.0),
            );
            params.insert("abs_z_mm".into(), json!(r.center[2]));
        } else {
            let (start, _end) = slot_map.get(&parent.id).copied().unwrap_or((0.0, 0.0));
            params.insert("axial_ref".into(), json!("left_tl"));
            params.insert(
                "axial_pos_mm".into(),
                json!(((r.center[0] - start) * 10.0).round() / 10.0),
            );
            params.insert("abs_x_mm".into(), json!(r.center[0]));
        }
        params.insert("angle_deg".into(), json!(angle));
        let id = doc.next_id("nozzle");
        doc.assembly_mut().attachments.push(Attachment {
            id: id.clone(),
            kind: "nozzle_manhole".into(),
            parent_id: Some(parent.id.clone()),
            component: Some(r.comp_name.clone()),
            params,
            extra: Map::new(),
        });
        adopted.push(json!({
            "id": id,
            "kind": "nozzle",
            "component": r.comp_name,
            "parent": parent.id,
            "angle_deg": angle,
        }));
    }

    let revision = store::save(&mut doc)?;
    Ok(json!({
        "ok": true,
        "adopted": adopted,
        "already_managed": already,
        "errors": errors,
        "data_revision": revision,
        "note": "未列入清单或收编失败的构件保持未纳管：插件不会移动、修改或删除它们",
    }))
}


pub(super) fn prefix_for(kind: &str) -> &'static str {
    match kind {
        "shell" => "shell",
        "elliptical_head" | "spherical_head" | "flat_head" => "head",
        _ => "comp",
    }
}


/// 管口主轴（世界系单位向量）：取法兰/接管外径圆柱的轴向。
pub(super) fn nozzle_axis_of(body: &str) -> Result<[f64; 3], crate::craft::plugin::types::PluginError> {
    let faces_reply = store::cmd("model.faces", json!({ "body": body }))?;
    let faces = parse_faces(&faces_reply);
    let mut groups = group_coaxial(&faces);
    groups.sort_by_key(|a| std::cmp::Reverse(a.1.len()));
    let (axis, _) = groups
        .first()
        .ok_or_else(|| failed("model.faces", format!("实体 {body} 没有可判读的圆柱面")))?;
    unit(axis).ok_or_else(|| failed("model.faces", "轴向向量退化"))
}


/// 方位角反查：与 angle_convention（0°=+Y，顺时针）一致，用插件自己的 radial_dir。
pub(super) fn nearest_angle(axis: &[f64; 3]) -> f64 {
    nearest_angle_with(axis, crate::core::pipeline::radial_dir)
}


/// 立式方位角反查：沿 -Z 俯视，0°=+Y，顺时针（90°=+X）。
pub(super) fn nearest_angle_vertical(axis: &[f64; 3]) -> f64 {
    nearest_angle_with(axis, crate::core::pipeline::radial_dir_vertical)
}


pub(super) fn nearest_angle_with(axis: &[f64; 3], dir_of: fn(f64) -> [f64; 3]) -> f64 {
    let axis = unit(axis).unwrap_or([0.0, 1.0, 0.0]);
    let mut best = 0.0_f64;
    let mut best_dot = -2.0_f64;
    for deg in 0..360u32 {
        let rd = dir_of(deg as f64);
        let d = dot(&rd, &axis);
        if d > best_dot {
            best_dot = d;
            best = deg as f64;
        }
    }
    if best_dot < 0.0 {
        best = (best + 180.0) % 360.0;
    }
    best
}


pub(super) fn tag_from_name(name: &str) -> Option<String> {
    let trimmed = name.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && (bytes[0] == b'N' || bytes[0] == b'M') {
        let rest = &trimmed[1..];
        if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
            // bytes[0] 是 u8，直接 to_string 会变成 "78"；用切片取字符。
            return Some(trimmed[..1].to_string() + rest);
        }
    }
    None
}


pub(super) fn auto_tag(assembly: Option<&crate::schema::Assembly>) -> String {
    let mut max = 0u32;
    if let Some(a) = assembly {
        for t in &a.attachments {
            if let Some(tag) = t.params.get("tag").and_then(|v| v.as_str()) {
                if let Some(num) = tag.strip_prefix('N').and_then(|s| s.parse::<u32>().ok()) {
                    max = max.max(num);
                }
            }
        }
    }
    format!("N{}", max + 1)
}

// ---------- 混编冲突扫描（供 pv-sync 调用，只读报告） ----------

