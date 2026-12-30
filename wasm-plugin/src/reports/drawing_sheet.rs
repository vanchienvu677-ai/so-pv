//! 工程交付清单入口包装与 2D 工程图三表合一输出。

use super::bom::build_bom;
use super::format::round3;
use super::nozzle_table::build_nozzle_table;
use crate::craft::plugin::types::PluginError;
use crate::panel;
use crate::schema::Document;
use crate::store;
use crate::tech_spec;
use serde_json::{json, Value};

pub fn run_bom(params: &Value) -> Result<Value, PluginError> {
    let include_fasteners = params
        .get("include_fasteners")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let snap = store::load()?;
    let doc = snap.document.unwrap_or_default();
    Ok(build_bom(&doc, include_fasteners))
}

pub fn run_nozzle_table(_params: &Value) -> Result<Value, PluginError> {
    let snap = store::load()?;
    let doc = snap.document.unwrap_or_default();
    Ok(build_nozzle_table(&doc))
}

/// 生成 2D 工程图三表合一数据包（技术特性表 + 管口表 + 设备明细表 BOM + GB/T 150.3-2024 强度筛查摘要）。
pub fn run_drawing_sheet(params: &Value) -> Result<Value, PluginError> {
    let snap = store::load()?;
    let doc = snap.document.unwrap_or_default();
    Ok(build_drawing_sheet(&doc, params))
}

/// 纯函数版本：供 pv-export 与打印资料包复用，避免重复读 storage。
pub(crate) fn build_drawing_sheet(doc: &Document, params: &Value) -> Value {
    let include_fasteners = params
        .get("include_fasteners")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let bom = build_bom(doc, include_fasteners);
    let nozzles = build_nozzle_table(doc);
    let strength = crate::strength::evaluate(doc);
    let vol_m3 = round3(panel::vessel_volume_m3(doc));

    let ch = doc.tech_spec.chambers.first();
    let chamber_count = doc.tech_spec.chambers.len();
    let p_des = ch
        .and_then(|c| c.design_pressure_mpa)
        .map(|v| format!("{v:.2} MPa"))
        .unwrap_or_else(|| "—".into());
    let t_des = ch
        .and_then(|c| c.design_temp_c)
        .map(|v| format!("{v:.0} °C"))
        .unwrap_or_else(|| "—".into());
    let med = ch.and_then(|c| c.medium.as_deref()).unwrap_or("—");
    let cat = tech_spec::category_label(&doc.tech_spec.vessel_category);
    let pt_min = strength
        .min_required_test_pressure_mpa
        .map(|v| format!("{v:.2} MPa"))
        .unwrap_or_else(|| "—".into());

    let mut tech_md = format!(
        "### 一、设计技术特性表\n| 项目 | 数值 |\n| :--- | :--- |\n| 设备位号 / 名称 | {} · {} |\n| 设计规范 | {} |\n| 容器类别 | {} |\n| 设计压力 / 温度 | {} / {} |\n| 介质 / 全容积 | {} / {:.3} m³ |\n| 设备净重 / 充水总重 | {:.1} kg / {:.1} kg |\n| 最小耐压试验压力 | {} |\n",
        if doc.tech_spec.vessel_tag.is_empty() { "—" } else { doc.tech_spec.vessel_tag.as_str() },
        doc.tech_spec.vessel_name,
        doc.tech_spec.design_code,
        cat,
        p_des,
        t_des,
        med,
        vol_m3,
        bom["total_metal_kg"].as_f64().unwrap_or(0.0),
        bom["hydro_total_kg"].as_f64().unwrap_or(0.0),
        pt_min,
    );
    if chamber_count >= 2 {
        tech_md.push_str("\n#### 各压力腔参数明细\n| 腔体 | 类别 | 设计压力 (MPa) | 设计温度 (°C) | 介质 | 腐蚀裕量 (mm) |\n| :--- | :--- | ---: | ---: | :--- | ---: |\n");
        for c in &doc.tech_spec.chambers {
            tech_md.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} |\n",
                c.name,
                c.vessel_category,
                c.design_pressure_mpa.map(|v| format!("{v:.2}")).unwrap_or_else(|| "—".into()),
                c.design_temp_c.map(|v| format!("{v:.0}")).unwrap_or_else(|| "—".into()),
                c.medium.as_deref().unwrap_or("—"),
                c.corrosion_allowance_mm.map(|v| format!("{v:.1}")).unwrap_or_else(|| "—".into()),
            ));
        }
    }

    let full_markdown = format!(
        "# 压力容器 2D 工程图三表合一数据包\n\n{}\n### 二、管口表\n{}\n\n### 三、设备零部件明细表（BOM）\n{}\n",
        tech_md,
        nozzles["markdown"].as_str().unwrap_or(""),
        bom["markdown"].as_str().unwrap_or(""),
    );

    json!({
        "ok": true,
        "kind": "drawing_sheet",
        "vessel_tag": doc.tech_spec.vessel_tag,
        "vessel_name": doc.tech_spec.vessel_name,
        "tech_spec_markdown": tech_md,
        "nozzle_table": nozzles,
        "bom": bom,
        "strength_check": strength,
        "markdown": full_markdown,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::Chamber;
    use serde_json::Map;

    #[test]
    fn multi_chamber_outputs_all_chambers_table() {
        let mut doc = Document::default();
        doc.tech_spec.vessel_tag = "E-101".into();
        doc.tech_spec.vessel_name = "管壳式换热器".into();
        for (id, name, p, t, med) in [
            ("c1", "壳程", 1.6, 150.0, "冷却水"),
            ("c2", "管程", 2.5, 220.0, "工艺气"),
        ] {
            doc.tech_spec.chambers.push(Chamber {
                id: id.into(),
                name: name.into(),
                vessel_category: "II".into(),
                design_pressure_mpa: Some(p),
                work_pressure_mpa: None,
                design_temp_c: Some(t),
                medium: Some(med.into()),
                medium_group: Some("second".into()),
                toxicity_hazard: None,
                corrosion_allowance_mm: Some(2.0),
                weld_efficiency: Some(0.85),
                ndt_method: None,
                ndt_ratio_pct: None,
                ndt_grade: None,
                pwht: None,
                test_medium: Some("water".into()),
                test_position: None,
                test_pressure_mpa: None,
                extra: Map::new(),
            });
        }
        let sheet = build_drawing_sheet(&doc, &json!({}));
        let md = sheet["tech_spec_markdown"].as_str().unwrap();
        assert!(md.contains("各压力腔参数明细"));
        assert!(md.contains("壳程"));
        assert!(md.contains("管程"));
        assert!(md.contains("工艺气"));
    }
}
