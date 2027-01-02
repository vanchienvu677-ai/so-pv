//! `so-env`（湖阳环保非标箱槽与水处理装备）SolidCraft Wasm 插件入口（v0.1.1）。
//!
//! 共 16 个通用入口（16/32，留 50% 余量），覆盖：
//! - 工程与向导：`env-init`、`env-wizard`（6 套全行业通用样板）、`env-ws-enter`、`env-refresh`；
//! - 箱体与钢构：`env-insert-basin`、`env-insert-stiffener-grid`、`env-insert-skid-frame`、`env-insert-lining`；
//! - 动设备与内件：`env-insert-agitator-beam`、`env-insert-scraper`、`env-insert-internal`（7 类内件）；
//! - 接管与通行：`env-insert-nozzle`（6 面真通孔）、`env-insert-access`（避让桥架护栏直梯）；
//! - 校核与导出：`env-check`、`env-export`（quote_json / bom_csv / report_html）、`env-delete`。

wit_bindgen::generate!({
    path: "wit/craft-plugin.wit",
    world: "panel-dialog-plugin",
});

mod builders;
mod cad;
mod panel;
mod store;

use craft::plugin::types::PluginError;
use env_schema::{
    check_project, compute_project_bom, export_bom_csv, list_presets, preset_by_id,
    AgitatorMount, AgitatorSpec, BasinAccessSpec, BasinSpec, BottomStyle, BoxLiningSpec,
    DetailLevel, EnvProjectDoc, HopperSpec, ImpellerKind, LiningKind, PartitionFlowType,
    PartitionSpec, PlanarNozzleSpec, ScraperKind, ScraperSpec, SkidFrameSpec, StiffenerGridSpec,
    SupportSpec, TopStyle, WaterInternalSpec,
};
use exports::craft::plugin::dialog_provider;
use exports::craft::plugin::entry::Guest;
use exports::craft::plugin::ui_provider;
use serde_json::{json, Value};

struct SoEnv;

fn parse_params(raw: &str) -> Result<Value, PluginError> {
    if raw.trim().is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_str(raw)
        .map_err(|e| store::invalid("params", format!("参数 JSON 解析失败：{e}")))
}

fn parse_detail_level(params: &Value) -> DetailLevel {
    match params
        .get("detail_level")
        .and_then(|v| v.as_str())
        .unwrap_or("standard")
    {
        "detailed" => DetailLevel::Detailed,
        _ => DetailLevel::Standard,
    }
}

fn find_basin_mut<'a>(doc: &'a mut EnvProjectDoc, params: &Value) -> Result<&'a mut BasinSpec, PluginError> {
    if doc.basins.is_empty() {
        return Err(store::invalid("basin_id", "当前工程尚未创建任何槽体，请先调用 env-init 或 env-wizard。"));
    }
    if let Some(id_or_tag) = params
        .get("basin_id")
        .or_else(|| params.get("basin_tag"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Some(b) = doc
            .basins
            .iter_mut()
            .find(|b| b.id == id_or_tag || b.tag == id_or_tag)
        {
            return Ok(b);
        }
        return Err(store::invalid("basin_id", format!("未找到槽体 {id_or_tag}")));
    }
    Ok(doc.basins.last_mut().unwrap())
}

fn ensure_doc() -> Result<EnvProjectDoc, PluginError> {
    Ok(store::load_doc()?.unwrap_or_default())
}

fn env_init(params: &Value) -> Result<Value, PluginError> {
    let mut doc = ensure_doc()?;
    if let Some(name) = params.get("project_name").and_then(|v| v.as_str()) {
        if !name.trim().is_empty() {
            doc.project_name = name.trim().to_string();
        }
    }
    doc.detail_level = parse_detail_level(params);
    store::save_doc(&mut doc)?;
    Ok(json!({
        "ok": true,
        "project_name": doc.project_name,
        "detail_level": doc.detail_level,
        "data_revision": doc.data_revision,
        "presets": list_presets()
    }))
}

/// 单槽尺寸覆写时等比缩放全部子件坐标与范围，避免子件穿出槽外。
fn scale_basin_children(b: &mut BasinSpec, old_l: f64, old_w: f64, old_h: f64) {
    let sx = b.length_mm / old_l.max(1.0);
    let sy = b.width_mm / old_w.max(1.0);
    let sz = b.height_mm / old_h.max(1.0);
    if (sx - 1.0).abs() < 1e-6 && (sy - 1.0).abs() < 1e-6 && (sz - 1.0).abs() < 1e-6 {
        return;
    }

    for pt in &mut b.partitions {
        if pt.normal_axis.eq_ignore_ascii_case("X") {
            pt.position_mm *= sx;
            pt.span_mm = [pt.span_mm[0] * sy, pt.span_mm[1] * sy];
        } else {
            pt.position_mm *= sy;
            pt.span_mm = [pt.span_mm[0] * sx, pt.span_mm[1] * sx];
        }
        if let Some(h) = pt.height_mm.as_mut() {
            *h *= sz;
        }
    }

    if let BottomStyle::HopperArray { hoppers } = &mut b.bottom_style {
        for hp in hoppers {
            hp.center_xy_mm = [hp.center_xy_mm[0] * sx, hp.center_xy_mm[1] * sy];
            let tx = (hp.top_size_mm[0] * sx).max(400.0);
            let ty = (hp.top_size_mm[1] * sy).max(400.0);
            hp.top_size_mm = [tx, ty];
            let bx = (hp.bot_size_mm[0] * sx).min((tx - 200.0).max(160.0)).max(160.0);
            let by = (hp.bot_size_mm[1] * sy).min((ty - 200.0).max(160.0)).max(160.0);
            hp.bot_size_mm = [bx, by];
            let min_depth = ((tx - bx).max(ty - by) * 0.5).max(300.0);
            hp.depth_mm = (hp.depth_mm * sz).max(min_depth);
        }
    }

    if let Some(sg) = &mut b.stiffener_grid {
        for el in &mut sg.horizontal_elevations_mm {
            *el *= sz;
        }
    }

    match &mut b.support {
        SupportSpec::ElevatedSkid(sk) => {
            for x in &mut sk.column_xs_mm {
                *x *= sx;
            }
        }
        SupportSpec::LegFrame { leg_xs_mm, .. } => {
            for x in leg_xs_mm {
                *x *= sx;
            }
        }
        _ => {}
    }

    let max_imp = (b.length_mm.min(b.width_mm) * 0.7).max(200.0);
    for ag in &mut b.agitators {
        ag.center_xy_mm = [ag.center_xy_mm[0] * sx, ag.center_xy_mm[1] * sy];
        let bs = if ag.beam_axis.eq_ignore_ascii_case("X") { sx } else { sy };
        ag.beam_span_mm = [ag.beam_span_mm[0] * bs, ag.beam_span_mm[1] * bs];
        if let Some(z) = ag.side_z_mm.as_mut() {
            *z *= sz;
        }
        ag.impeller_od_mm = (ag.impeller_od_mm * sx.min(sy)).min(max_imp);
    }

    for sc in &mut b.scrapers {
        sc.center_xy_mm = [sc.center_xy_mm[0] * sx, sc.center_xy_mm[1] * sy];
        sc.baffle_cyl_z_mm = [sc.baffle_cyl_z_mm[0] * sz, sc.baffle_cyl_z_mm[1] * sz];
        if let Some(tr) = sc.travel_x_range_mm.as_mut() {
            *tr = [tr[0] * sx, tr[1] * sx];
        }
    }

    for it in &mut b.internals {
        match it {
            WaterInternalSpec::InclinedPlate {
                x_range_mm,
                y_range_mm,
                z_bottom_mm,
                plate_height_mm,
                avoid_center_xy_mm,
                ..
            } => {
                *x_range_mm = [x_range_mm[0] * sx, x_range_mm[1] * sx];
                *y_range_mm = [y_range_mm[0] * sy, y_range_mm[1] * sy];
                *z_bottom_mm *= sz;
                *plate_height_mm = (*plate_height_mm * sz).max(200.0);
                if let Some(ac) = avoid_center_xy_mm.as_mut() {
                    *ac = [ac[0] * sx, ac[1] * sy];
                }
            }
            WaterInternalSpec::WeirTrough {
                x_range_mm,
                y_centers_mm,
                z_top_mm,
                ..
            } => {
                *x_range_mm = [x_range_mm[0] * sx, x_range_mm[1] * sx];
                for yc in y_centers_mm {
                    *yc *= sy;
                }
                *z_top_mm *= sz;
            }
            WaterInternalSpec::FrpGrating {
                x_range_mm,
                y_range_mm,
                shaft_holes,
                ..
            } => {
                *x_range_mm = [x_range_mm[0] * sx, x_range_mm[1] * sx];
                *y_range_mm = [y_range_mm[0] * sy, y_range_mm[1] * sy];
                for sh in shaft_holes {
                    sh[0] *= sx;
                    sh[1] *= sy;
                }
            }
            WaterInternalSpec::PerforatedPipe {
                x_range_mm,
                y_range_mm,
                z_mm,
                ..
            }
            | WaterInternalSpec::PackingGrid {
                x_range_mm,
                y_range_mm,
                z_mm,
                ..
            } => {
                *x_range_mm = [x_range_mm[0] * sx, x_range_mm[1] * sx];
                *y_range_mm = [y_range_mm[0] * sy, y_range_mm[1] * sy];
                *z_mm *= sz;
            }
            WaterInternalSpec::HeatingCoil {
                x_range_mm,
                y_mm,
                z_range_mm,
                ..
            } => {
                *x_range_mm = [x_range_mm[0] * sx, x_range_mm[1] * sx];
                *y_mm *= sy;
                *z_range_mm = [z_range_mm[0] * sz, z_range_mm[1] * sz];
            }
            WaterInternalSpec::Baffle {
                x_mm,
                y_range_mm,
                z_range_mm,
                ..
            } => {
                *x_mm *= sx;
                *y_range_mm = [y_range_mm[0] * sy, y_range_mm[1] * sy];
                *z_range_mm = [z_range_mm[0] * sz, z_range_mm[1] * sz];
            }
        }
    }

    for nz in &mut b.nozzles {
        let [x, y, z] = nz.center_mm;
        nz.center_mm = match nz.face.as_str() {
            "-X" => [0.0, y * sy, z * sz],
            "+X" => [b.length_mm, y * sy, z * sz],
            "-Y" => [x * sx, 0.0, z * sz],
            "+Y" => [x * sx, b.width_mm, z * sz],
            "-Z" => [x * sx, y * sy, 0.0],
            "+Z" => [x * sx, y * sy, b.height_mm],
            _ => [x * sx, y * sy, z * sz],
        };
    }

    if let Some(acc) = &mut b.access {
        if let Some(wr) = acc.walkway_rect_mm.as_mut() {
            *wr = [wr[0] * sx, wr[1] * sx, wr[2] * sy, wr[3] * sy];
        }
        acc.ladder_offset_mm *= sy;
        for bi in acc
            .extra_blocked_y_minus
            .iter_mut()
            .chain(acc.extra_blocked_y_plus.iter_mut())
        {
            bi.start_mm *= sx;
            bi.end_mm *= sx;
            if let Some(tz) = bi.bridge_top_z_offset_mm.as_mut() {
                *tz *= sz;
            }
        }
    }
}

fn env_wizard(params: &Value) -> Result<Value, PluginError> {
    let preset_id = params
        .get("preset")
        .and_then(|v| v.as_str())
        .unwrap_or("react_and_sed_suite");
    let detail = parse_detail_level(params);

    let build_geometry = params
        .get("build_geometry")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);

    // 清理上一工程的旧槽体组件，避免切换样板时画布残留
    if build_geometry {
        if let Ok(Some(prev)) = store::load_doc() {
            for pb in &prev.basins {
                let cname = pb
                    .component_name
                    .clone()
                    .unwrap_or_else(|| builders::canonical_component_name(pb));
                let _ = cad::delete_component_best_effort(&cname);
            }
        }
    }

    let mut doc = preset_by_id(preset_id, detail).ok_or_else(|| {
        store::invalid(
            "preset",
            format!("未知样板 {preset_id}（支持 react_and_sed_suite / multi_stage_react_tank / inclined_plate_sed_basin / neutralization_basin / pickling_heating_tank / aeration_filter_basin）"),
        )
    })?;

    if let Some(name) = params.get("project_name").and_then(|v| v.as_str()) {
        if !name.trim().is_empty() {
            doc.project_name = name.trim().to_string();
        }
    }
    if let Some(mat) = params.get("material").and_then(|v| v.as_str()) {
        if !mat.trim().is_empty() {
            for b in &mut doc.basins {
                b.material = mat.trim().to_string();
            }
        }
    }
    // 支持按比例缩放单槽尺寸（联动隔板/搅拌/内件/接管/走道）
    if doc.basins.len() == 1 {
        let b = &mut doc.basins[0];
        let (old_l, old_w, old_h) = (b.length_mm, b.width_mm, b.height_mm);
        if let Some(l) = params.get("length_mm").and_then(|v| v.as_f64()) {
            b.length_mm = l.max(600.0);
        }
        if let Some(w) = params.get("width_mm").and_then(|v| v.as_f64()) {
            b.width_mm = w.max(600.0);
        }
        if let Some(h) = params.get("height_mm").and_then(|v| v.as_f64()) {
            b.height_mm = h.max(600.0);
        }
        scale_basin_children(b, old_l, old_w, old_h);
    }

    if build_geometry {
        for b in &mut doc.basins {
            builders::build_full_basin(b, detail)?;
        }
        cad::activate_root()?;
    }

    store::save_doc(&mut doc)?;
    let _ = panel::refresh_with_doc(&doc);
    let bom = compute_project_bom(&doc);
    let chk = check_project(&doc);
    Ok(json!({
        "ok": true,
        "preset": preset_id,
        "detail_level": detail,
        "basin_count": doc.basins.len(),
        "data_revision": doc.data_revision,
        "summary": bom.summary,
        "check_ok": chk.ok,
        "warnings": chk.warning_count
    }))
}

fn env_ws_enter(params: &Value) -> Result<Value, PluginError> {
    let ws = params
        .get("workspace")
        .and_then(|v| v.as_str())
        .unwrap_or("envbasin");
    Ok(json!({
        "ok": true,
        "workspace": ws,
        "message": "已进入环保非标箱槽与水处理工作区"
    }))
}

fn env_refresh(params: &Value) -> Result<Value, PluginError> {
    // design.changed 监听器只有 1M fuel 预算，禁止读取 storage.get 或全量算量
    if params.get("design").is_some() {
        let msg = "设计已更改 · 点工具栏「刷新」更新环保非标槽统计";
        let _ = panel::refresh_hint(msg);
        return Ok(json!({
            "ok": true,
            "mode": "hint",
            "status": { "message": msg }
        }));
    }
    let doc = store::load_doc()?;
    let msg = match &doc {
        Some(d) => {
            let _ = panel::refresh_with_doc(d);
            format!(
                "已加载 {} 座非标槽（修订 {}）",
                d.basins.len(),
                d.data_revision
            )
        }
        None => {
            let _ = panel::refresh_hint("当前设计尚未初始化环保非标槽工程");
            "当前设计尚未初始化环保非标槽工程".into()
        }
    };
    Ok(json!({
        "ok": true,
        "mode": "full",
        "status": { "message": msg }
    }))
}

fn env_insert_basin(params: &Value) -> Result<Value, PluginError> {
    let mut doc = ensure_doc()?;
    let idx = doc.basins.len() + 1;
    let tag = params
        .get("tag")
        .and_then(|v| v.as_str())
        .unwrap_or("T-01")
        .to_string();
    let name = params
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("矩形非标槽")
        .to_string();
    let length_mm = params.get("length_mm").and_then(|v| v.as_f64()).unwrap_or(4000.0).max(500.0);
    let width_mm = params.get("width_mm").and_then(|v| v.as_f64()).unwrap_or(2000.0).max(500.0);
    let height_mm = params.get("height_mm").and_then(|v| v.as_f64()).unwrap_or(2500.0).max(500.0);
    let bottom_thk_mm = params.get("bottom_thk_mm").and_then(|v| v.as_f64()).unwrap_or(10.0).max(4.0);
    let wall_thk_mm = params.get("wall_thk_mm").and_then(|v| v.as_f64()).unwrap_or(6.0).max(4.0);
    let material = params.get("material").and_then(|v| v.as_str()).unwrap_or("Q235B").to_string();
    let oy = params.get("origin_y_mm").and_then(|v| v.as_f64()).unwrap_or((idx - 1) as f64 * 4500.0);
    let oz = params.get("origin_z_mm").and_then(|v| v.as_f64()).unwrap_or(0.0);

    let comp_count = params.get("compartments").and_then(|v| v.as_u64()).unwrap_or(1).clamp(1, 10) as usize;
    let mut partitions = Vec::new();
    for ci in 1..comp_count {
        partitions.push(PartitionSpec {
            id: format!("p{ci}"),
            normal_axis: "X".into(),
            position_mm: length_mm * (ci as f64) / (comp_count as f64),
            span_mm: [0.0, width_mm],
            thk_mm: wall_thk_mm,
            height_mm: None,
            flow_type: PartitionFlowType::FullWall,
        });
    }

    let bottom_style = match params.get("bottom_type").and_then(|v| v.as_str()).unwrap_or("flat") {
        "sloped" => BottomStyle::Sloped { slope_deg: 2.0, axis: "X".into() },
        "hopper" => BottomStyle::HopperArray {
            hoppers: vec![HopperSpec {
                id: "hopper_1".into(),
                center_xy_mm: [length_mm * 0.5, width_mm * 0.5],
                top_size_mm: [(length_mm - 80.0).min(width_mm - 40.0), width_mm - 40.0],
                bot_size_mm: [600.0, 600.0],
                depth_mm: 1100.0,
                bot_z_offset_mm: -100.0,
                thk_mm: 8.0,
                material: material.clone(),
            }],
        },
        _ => BottomStyle::Flat,
    };

    let top_style = match params.get("top_type").and_then(|v| v.as_str()).unwrap_or("open") {
        "removable_cover" => TopStyle::RemovableFlatCover { flange_width_mm: 80.0, thk_mm: 8.0 },
        "partial_cover" => TopStyle::PartialCover,
        _ => TopStyle::Open,
    };

    let mut basin = BasinSpec {
        id: format!("basin_{idx}"),
        component_name: None,
        tag: tag.clone(),
        name,
        origin_mm: [0.0, oy, oz],
        length_mm,
        width_mm,
        height_mm,
        bottom_thk_mm,
        wall_thk_mm,
        material,
        bottom_style,
        top_style,
        support: SupportSpec::GroundFlat,
        partitions,
        stiffener_grid: None,
        lining: None,
        agitators: Vec::new(),
        scrapers: Vec::new(),
        internals: Vec::new(),
        nozzles: Vec::new(),
        access: None,
    };

    if params.get("build_geometry").and_then(|v| v.as_bool()).unwrap_or(true) {
        builders::build_full_basin(&mut basin, doc.detail_level)?;
    }
    doc.basins.push(basin);
    store::save_doc(&mut doc)?;
    let _ = panel::refresh_with_doc(&doc);
    Ok(json!({ "ok": true, "tag": tag, "basin_count": doc.basins.len() }))
}

fn env_insert_stiffener_grid(params: &Value) -> Result<Value, PluginError> {
    let mut doc = ensure_doc()?;
    let detail = doc.detail_level;
    let b = find_basin_mut(&mut doc, params)?;
    let sg = StiffenerGridSpec {
        vertical_steel: params.get("vertical_steel").and_then(|v| v.as_str()).unwrap_or("[14a").to_string(),
        vertical_spacing_mm: params.get("vertical_spacing_mm").and_then(|v| v.as_f64()).unwrap_or(1000.0).max(400.0),
        horizontal_steel: params.get("horizontal_steel").and_then(|v| v.as_str()).unwrap_or("L75x6").to_string(),
        horizontal_elevations_mm: vec![b.height_mm * 0.35, b.height_mm * 0.68],
        rim_steel: params.get("rim_steel").and_then(|v| v.as_str()).unwrap_or("[16a").to_string(),
    };
    b.stiffener_grid = Some(sg);
    if params.get("build_geometry").and_then(|v| v.as_bool()).unwrap_or(true) {
        builders::rebuild_basin(b, detail)?;
    }
    let tag = b.tag.clone();
    store::save_doc(&mut doc)?;
    let _ = panel::refresh_with_doc(&doc);
    Ok(json!({ "ok": true, "tag": tag }))
}

fn env_insert_skid_frame(params: &Value) -> Result<Value, PluginError> {
    let mut doc = ensure_doc()?;
    let detail = doc.detail_level;
    let b = find_basin_mut(&mut doc, params)?;
    let h = params.get("height_mm").and_then(|v| v.as_f64()).unwrap_or(1700.0).max(400.0);
    let kind = params.get("support_type").and_then(|v| v.as_str()).unwrap_or("elevated_skid");
    b.origin_mm[2] = h;
    if kind == "leg_frame" {
        b.support = SupportSpec::LegFrame {
            height_mm: h,
            leg_steel: params.get("beam_steel").and_then(|v| v.as_str()).unwrap_or("[10").to_string(),
            leg_xs_mm: vec![150.0, b.length_mm * 0.5, b.length_mm - 150.0],
            base_plate_mm: [180.0, 180.0, 10.0],
        };
    } else {
        let cols = params.get("column_rows").and_then(|v| v.as_u64()).unwrap_or(4).clamp(2, 8) as usize;
        let xs: Vec<f64> = (0..cols)
            .map(|i| 100.0 + (b.length_mm - 200.0) * (i as f64) / ((cols - 1) as f64))
            .collect();
        b.support = SupportSpec::ElevatedSkid(SkidFrameSpec {
            height_mm: h,
            beam_steel: params.get("beam_steel").and_then(|v| v.as_str()).unwrap_or("I20a").to_string(),
            column_od_mm: params.get("column_od_mm").and_then(|v| v.as_f64()).unwrap_or(159.0),
            column_thk_mm: 6.0,
            column_xs_mm: xs,
            brace_steel: params.get("brace_steel").and_then(|v| v.as_str()).unwrap_or("L63x6").to_string(),
            base_plate_mm: [250.0, 250.0, 12.0],
        });
    }
    if params.get("build_geometry").and_then(|v| v.as_bool()).unwrap_or(true) {
        builders::rebuild_basin(b, detail)?;
    }
    let tag = b.tag.clone();
    store::save_doc(&mut doc)?;
    let _ = panel::refresh_with_doc(&doc);
    Ok(json!({ "ok": true, "tag": tag, "height_mm": h }))
}

fn env_insert_lining(params: &Value) -> Result<Value, PluginError> {
    let mut doc = ensure_doc()?;
    let detail = doc.detail_level;
    let b = find_basin_mut(&mut doc, params)?;
    let kind = match params.get("lining_kind").and_then(|v| v.as_str()).unwrap_or("pre_vulc_butyl") {
        "hot_vulc_butyl" => LiningKind::HotVulcButylRubber,
        "pe" => LiningKind::Pe,
        "po" => LiningKind::Po,
        "ptfe" => LiningKind::Ptfe,
        "glass_flake" => LiningKind::GlassFlake,
        "epoxy" => LiningKind::EpoxyPaint,
        _ => LiningKind::PreVulcButylRubber,
    };
    let thk = params.get("thickness_mm").and_then(|v| v.as_f64()).unwrap_or(3.0).max(0.4);
    b.lining = Some(BoxLiningSpec {
        kind,
        thickness_mm: thk,
        top_wrap_mm: params.get("top_wrap_mm").and_then(|v| v.as_f64()).unwrap_or(50.0),
        coverage_height_mm: None,
    });
    if params.get("build_geometry").and_then(|v| v.as_bool()).unwrap_or(true) {
        builders::rebuild_basin(b, detail)?;
    }
    let bom = env_schema::compute_basin_bom(b);
    let tag = b.tag.clone();
    store::save_doc(&mut doc)?;
    let _ = panel::refresh_with_doc(&doc);
    Ok(json!({ "ok": true, "tag": tag, "lining_area_m2": bom.summary.lining_m2 }))
}

fn env_insert_agitator_beam(params: &Value) -> Result<Value, PluginError> {
    let mut doc = ensure_doc()?;
    let detail = doc.detail_level;
    let b = find_basin_mut(&mut doc, params)?;
    let id = format!("ag_{}", b.agitators.len() + 1);
    let cx = params.get("center_x_mm").and_then(|v| v.as_f64()).unwrap_or(b.length_mm * 0.5);
    let cy = params.get("center_y_mm").and_then(|v| v.as_f64()).unwrap_or(b.width_mm * 0.5);
    let mount = if params.get("mount").and_then(|v| v.as_str()) == Some("side_entry") {
        AgitatorMount::SideEntry
    } else {
        AgitatorMount::TopBeam
    };
    let impeller = match params.get("impeller").and_then(|v| v.as_str()).unwrap_or("pitched_blade") {
        "turbine" => ImpellerKind::Turbine,
        "propeller" => ImpellerKind::Propeller,
        "anchor" => ImpellerKind::Anchor,
        _ => ImpellerKind::PitchedBlade,
    };
    let beam_axis = params.get("beam_axis").and_then(|v| v.as_str()).unwrap_or("Y").to_string();
    let span_hi = if beam_axis == "X" { b.length_mm } else { b.width_mm };
    b.agitators.push(AgitatorSpec {
        id,
        mount,
        impeller,
        center_xy_mm: [cx, cy],
        beam_axis,
        beam_span_mm: [0.0, span_hi],
        beam_steel: params.get("beam_steel").and_then(|v| v.as_str()).unwrap_or("[12.6").to_string(),
        motor_kw: params.get("motor_kw").and_then(|v| v.as_f64()).unwrap_or(7.5),
        shaft_od_mm: params.get("shaft_od_mm").and_then(|v| v.as_f64()).unwrap_or(89.0),
        bottom_clearance_mm: params.get("bottom_clearance_mm").and_then(|v| v.as_f64()).unwrap_or(350.0),
        impeller_od_mm: params.get("impeller_od_mm").and_then(|v| v.as_f64()).unwrap_or(1000.0),
        impeller_stages: params.get("impeller_stages").and_then(|v| v.as_u64()).unwrap_or(2) as u32,
        side_face: params.get("side_face").and_then(|v| v.as_str()).map(String::from),
        side_z_mm: params.get("side_z_mm").and_then(|v| v.as_f64()),
    });
    if params.get("build_geometry").and_then(|v| v.as_bool()).unwrap_or(true) {
        builders::rebuild_basin(b, detail)?;
    }
    let cnt = b.agitators.len();
    store::save_doc(&mut doc)?;
    let _ = panel::refresh_with_doc(&doc);
    Ok(json!({ "ok": true, "agitator_count": cnt }))
}

fn env_insert_scraper(params: &Value) -> Result<Value, PluginError> {
    let mut doc = ensure_doc()?;
    let detail = doc.detail_level;
    let b = find_basin_mut(&mut doc, params)?;
    let kind = if params.get("scraper_kind").and_then(|v| v.as_str()) == Some("bridge_traveling") {
        ScraperKind::BridgeTraveling
    } else {
        ScraperKind::CenterDrive
    };
    let cx = params.get("center_x_mm").and_then(|v| v.as_f64()).unwrap_or(b.length_mm * 0.5);
    let cy = params.get("center_y_mm").and_then(|v| v.as_f64()).unwrap_or(b.width_mm * 0.5);
    let sc = ScraperSpec {
        id: format!("sc_{}", b.scrapers.len() + 1),
        kind,
        center_xy_mm: [cx, cy],
        bridge_width_mm: params.get("bridge_width_mm").and_then(|v| v.as_f64()).unwrap_or(800.0),
        bridge_steel: "[16a".into(),
        shaft_od_mm: 89.0,
        baffle_cyl_od_mm: 220.0,
        baffle_cyl_z_mm: [1200.0, (b.height_mm - 650.0).max(1600.0)],
        hopper_clearance_mm: params.get("hopper_clearance_mm").and_then(|v| v.as_f64()).unwrap_or(45.0),
        hopper_id: b.hoppers().first().map(|h| h.id.clone()),
        travel_x_range_mm: None,
    };
    b.scrapers.push(sc);
    if params.get("build_geometry").and_then(|v| v.as_bool()).unwrap_or(true) {
        builders::rebuild_basin(b, detail)?;
    }
    let cnt = b.scrapers.len();
    store::save_doc(&mut doc)?;
    let _ = panel::refresh_with_doc(&doc);
    Ok(json!({ "ok": true, "scraper_count": cnt }))
}

fn env_insert_internal(params: &Value) -> Result<Value, PluginError> {
    let mut doc = ensure_doc()?;
    let detail = doc.detail_level;
    let b = find_basin_mut(&mut doc, params)?;
    let kind = params.get("kind").and_then(|v| v.as_str()).unwrap_or("inclined_plate");
    let id = format!("{kind}_{}", b.internals.len() + 1);
    let x0 = params.get("x_start_mm").and_then(|v| v.as_f64()).unwrap_or(200.0);
    let x1 = params.get("x_end_mm").and_then(|v| v.as_f64()).unwrap_or((b.length_mm - 200.0).max(x0 + 300.0));
    let y0 = params.get("y_start_mm").and_then(|v| v.as_f64()).unwrap_or(150.0);
    let y1 = params.get("y_end_mm").and_then(|v| v.as_f64()).unwrap_or((b.width_mm - 150.0).max(y0 + 300.0));

    let item = match kind {
        "weir_trough" => WaterInternalSpec::WeirTrough {
            id,
            x_range_mm: [x0, x1],
            y_centers_mm: vec![b.width_mm * 0.25, b.width_mm * 0.5, b.width_mm * 0.75],
            width_mm: 200.0,
            depth_mm: 220.0,
            z_top_mm: (b.height_mm - 250.0).max(800.0),
            notch_pitch_mm: 360.0,
            material: "S30408".into(),
            wall_thk_mm: 3.0,
        },
        "frp_grating" => WaterInternalSpec::FrpGrating {
            id,
            x_range_mm: [x0, x1],
            y_range_mm: [y0, y1],
            thickness_mm: 30.0,
            shaft_holes: Vec::new(),
            panels: params.get("panels").and_then(|v| v.as_u64()).unwrap_or(2) as u32,
            material: "FRP".into(),
        },
        "perforated_pipe" => WaterInternalSpec::PerforatedPipe {
            id,
            x_range_mm: [x0, x1],
            y_range_mm: [y0, y1],
            z_mm: params.get("z_mm").and_then(|v| v.as_f64()).unwrap_or(200.0),
            header_dn: 100,
            branch_dn: 50,
            branch_count: 6,
            material: "S30408".into(),
        },
        "packing_grid" => WaterInternalSpec::PackingGrid {
            id,
            x_range_mm: [x0, x1],
            y_range_mm: [y0, y1],
            z_mm: params.get("z_mm").and_then(|v| v.as_f64()).unwrap_or(600.0),
            bar_height_mm: 60.0,
            bar_pitch_mm: 180.0,
            material: "S30408".into(),
        },
        "heating_coil" => WaterInternalSpec::HeatingCoil {
            id,
            x_range_mm: [x0, x1],
            y_mm: params.get("y_mm").and_then(|v| v.as_f64()).unwrap_or(200.0),
            z_range_mm: [260.0, (b.height_mm - 380.0).max(600.0)],
            pipe_od_mm: params.get("pipe_od_mm").and_then(|v| v.as_f64()).unwrap_or(48.0),
            pipe_thk_mm: 3.5,
            passes: 6,
            material: "S31603".into(),
        },
        "baffle" => WaterInternalSpec::Baffle {
            id,
            x_mm: (x0 + x1) * 0.5,
            y_range_mm: [y0, y1],
            z_range_mm: [200.0, b.height_mm - 200.0],
            thickness_mm: 6.0,
            material: b.material.clone(),
        },
        _ => WaterInternalSpec::InclinedPlate {
            id,
            x_range_mm: [x0, x1],
            y_range_mm: [y0, y1],
            z_bottom_mm: 1200.0,
            plate_height_mm: 866.0,
            angle_deg: 60.0,
            pitch_mm: 160.0,
            avoid_center_xy_mm: None,
            avoid_radius_mm: 160.0,
            material: "PP".into(),
        },
    };
    b.internals.push(item);
    if params.get("build_geometry").and_then(|v| v.as_bool()).unwrap_or(true) {
        builders::rebuild_basin(b, detail)?;
    }
    let cnt = b.internals.len();
    store::save_doc(&mut doc)?;
    let _ = panel::refresh_with_doc(&doc);
    Ok(json!({ "ok": true, "kind": kind, "internal_count": cnt }))
}

fn env_insert_nozzle(params: &Value) -> Result<Value, PluginError> {
    let mut doc = ensure_doc()?;
    let detail = doc.detail_level;
    let b = find_basin_mut(&mut doc, params)?;
    let face = params.get("face").and_then(|v| v.as_str()).unwrap_or("-X").to_string();
    let dn = params.get("dn").and_then(|v| v.as_u64()).unwrap_or(150) as u32;
    let default_c = match face.as_str() {
        "+X" => [b.length_mm, b.width_mm * 0.5, b.height_mm * 0.75],
        "-Y" => [b.length_mm * 0.5, 0.0, 400.0],
        "+Y" => [b.length_mm * 0.5, b.width_mm, b.height_mm * 0.75],
        "-Z" => [b.length_mm * 0.5, b.width_mm * 0.5, 0.0],
        "+Z" => [b.length_mm * 0.5, b.width_mm * 0.5, b.height_mm],
        _ => [0.0, b.width_mm * 0.5, b.height_mm * 0.75],
    };
    let nz = PlanarNozzleSpec {
        id: format!("n_{}", b.nozzles.len() + 1),
        tag: params.get("tag").and_then(|v| v.as_str()).unwrap_or("接管").to_string(),
        face,
        center_mm: [
            params.get("x_mm").and_then(|v| v.as_f64()).unwrap_or(default_c[0]),
            params.get("y_mm").and_then(|v| v.as_f64()).unwrap_or(default_c[1]),
            params.get("z_mm").and_then(|v| v.as_f64()).unwrap_or(default_c[2]),
        ],
        dn,
        projection_mm: params.get("projection_mm").and_then(|v| v.as_f64()).unwrap_or(220.0),
        cut_opening: params.get("cut_opening").and_then(|v| v.as_bool()).unwrap_or(true),
        lined_flange: params.get("lined_flange").and_then(|v| v.as_bool()).unwrap_or(true),
        pn_bar: Some(10),
    };
    b.nozzles.push(nz);
    if params.get("build_geometry").and_then(|v| v.as_bool()).unwrap_or(true) {
        builders::rebuild_basin(b, detail)?;
    }
    let cnt = b.nozzles.len();
    store::save_doc(&mut doc)?;
    let _ = panel::refresh_with_doc(&doc);
    Ok(json!({ "ok": true, "nozzle_count": cnt }))
}

fn env_insert_access(params: &Value) -> Result<Value, PluginError> {
    let mut doc = ensure_doc()?;
    let detail = doc.detail_level;
    let b = find_basin_mut(&mut doc, params)?;
    let with_walkway = params.get("with_walkway").and_then(|v| v.as_bool()).unwrap_or(false);
    b.access = Some(BasinAccessSpec {
        walkway_rect_mm: if with_walkway {
            Some([0.0, b.length_mm, (b.width_mm - 1000.0).max(0.0), b.width_mm])
        } else {
            None
        },
        guardrail_edges: vec!["-Y".into(), "+Y".into(), "-X".into(), "+X".into()],
        guardrail_height_mm: 1050.0,
        ladder_edge: if params.get("with_ladder").and_then(|v| v.as_bool()).unwrap_or(true) {
            Some("+X".into())
        } else {
            None
        },
        ladder_offset_mm: b.width_mm * 0.5,
        with_cage: params.get("with_cage").and_then(|v| v.as_bool()).unwrap_or(true),
        extra_blocked_y_minus: Vec::new(),
        extra_blocked_y_plus: Vec::new(),
    });
    if params.get("build_geometry").and_then(|v| v.as_bool()).unwrap_or(true) {
        builders::rebuild_basin(b, detail)?;
    }
    let tag = b.tag.clone();
    store::save_doc(&mut doc)?;
    let _ = panel::refresh_with_doc(&doc);
    Ok(json!({ "ok": true, "tag": tag }))
}

fn env_check() -> Result<Value, PluginError> {
    let doc = ensure_doc()?;
    let rep = check_project(&doc);
    serde_json::to_value(rep).map_err(|e| store::failed(e.to_string()))
}

fn env_export(params: &Value) -> Result<Value, PluginError> {
    let doc = ensure_doc()?;
    let fmt = params.get("format").and_then(|v| v.as_str()).unwrap_or("quote_json");
    let bom = compute_project_bom(&doc);
    match fmt {
        "bom_csv" => Ok(json!({
            "ok": true,
            "format": "bom_csv",
            "csv": export_bom_csv(&bom),
            "summary": bom.summary
        })),
        "report_html" => {
            let mut rows = String::new();
            for br in &bom.basins {
                for r in &br.bom_rows {
                    rows.push_str(&format!(
                        "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                        br.basin_tag, r.item_no, r.part_name, r.spec, r.material, r.weight_kg, r.area_m2, r.quote_category
                    ));
                }
            }
            let html = format!(
                "<html><body><h2>{} — BOM 汇总报告</h2><table border='1'><tr><th>位号</th><th>件号</th><th>名称</th><th>规格</th><th>材质</th><th>重(kg)</th><th>面积(m²)</th><th>归类</th></tr>{}</table></body></html>",
                doc.project_name, rows
            );
            Ok(json!({ "ok": true, "format": "report_html", "html": html, "summary": bom.summary }))
        }
        _ => Ok(json!({
            "ok": true,
            "format": "quote_json",
            "report": bom
        })),
    }
}

fn env_delete(params: &Value) -> Result<Value, PluginError> {
    let mut doc = ensure_doc()?;
    let target = params
        .get("basin_id")
        .or_else(|| params.get("basin_tag"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let to_remove: Vec<String> = doc
        .basins
        .iter()
        .filter(|b| b.id == target || b.tag == target)
        .map(|b| {
            b.component_name
                .clone()
                .unwrap_or_else(|| builders::canonical_component_name(b))
        })
        .collect();
    for cname in &to_remove {
        cad::delete_component_best_effort(cname)?;
    }
    let before = doc.basins.len();
    doc.basins.retain(|b| b.id != target && b.tag != target);
    store::save_doc(&mut doc)?;
    let _ = panel::refresh_with_doc(&doc);
    Ok(json!({
        "ok": true,
        "removed": before.saturating_sub(doc.basins.len()),
        "remaining": doc.basins.len()
    }))
}

impl Guest for SoEnv {
    fn execute(entry: String, params: String) -> Result<String, PluginError> {
        let val = parse_params(&params)?;
        let out = match entry.as_str() {
            "env-init" => env_init(&val)?,
            "env-wizard" => env_wizard(&val)?,
            "env-ws-enter" => env_ws_enter(&val)?,
            "env-refresh" => env_refresh(&val)?,
            "env-insert-basin" => env_insert_basin(&val)?,
            "env-insert-stiffener-grid" => env_insert_stiffener_grid(&val)?,
            "env-insert-skid-frame" => env_insert_skid_frame(&val)?,
            "env-insert-lining" => env_insert_lining(&val)?,
            "env-insert-agitator-beam" => env_insert_agitator_beam(&val)?,
            "env-insert-scraper" => env_insert_scraper(&val)?,
            "env-insert-internal" => env_insert_internal(&val)?,
            "env-insert-nozzle" => env_insert_nozzle(&val)?,
            "env-insert-access" => env_insert_access(&val)?,
            "env-check" => env_check()?,
            "env-export" => env_export(&val)?,
            "env-delete" => env_delete(&val)?,
            other => return Err(store::invalid("entry", format!("未知入口 {other}"))),
        };
        serde_json::to_string(&out).map_err(|e| store::failed(format!("输出序列化失败：{e}")))
    }
}

impl ui_provider::Guest for SoEnv {
    fn describe() -> craft::plugin::ui::Declarations {
        panel::declarations()
    }

    fn on_event(_event: craft::plugin::ui::UiEvent) -> Result<(), PluginError> {
        Ok(())
    }

    fn on_enter(_workspace: String) -> Result<(), PluginError> {
        let _ = panel::refresh_hint("已进入环保非标槽工作区 · 点「刷新」加载统计");
        Ok(())
    }

    fn on_exit(_workspace: String) -> Result<(), PluginError> {
        Ok(())
    }
}

impl dialog_provider::Guest for SoEnv {
    fn update_fields(entry: String, values: String) -> Result<String, PluginError> {
        let needs_basin = matches!(
            entry.as_str(),
            "env-insert-stiffener-grid"
                | "env-insert-skid-frame"
                | "env-insert-lining"
                | "env-insert-agitator-beam"
                | "env-insert-scraper"
                | "env-insert-internal"
                | "env-insert-nozzle"
                | "env-insert-access"
                | "env-delete"
        );
        if !needs_basin {
            return Ok("{}".into());
        }
        let Ok(Some(doc)) = store::load_doc() else {
            return Ok("{}".into());
        };
        if doc.basins.is_empty() {
            return Ok("{}".into());
        }
        let choices: Vec<Value> = doc
            .basins
            .iter()
            .map(|b| {
                json!({
                    "const": b.tag,
                    "title": format!("{} — {}", b.tag, b.name)
                })
            })
            .collect();
        let cur = serde_json::from_str::<Value>(&values)
            .ok()
            .and_then(|v| v.get("basin_tag").and_then(|t| t.as_str()).map(String::from))
            .unwrap_or_default();
        let cur_valid = !cur.is_empty() && doc.basins.iter().any(|b| b.tag == cur || b.id == cur);
        let mut patch = json!({
            "basin_tag": {
                "choices": choices
            }
        });
        if !cur_valid {
            if let Some(last) = doc.basins.last() {
                patch["basin_tag"]["default"] = json!(last.tag);
            }
        }
        Ok(patch.to_string())
    }
}

export!(SoEnv);
