//! 管口表生成（附带壳体外/内表面展开弧长）。

use super::format::{csv_escape, round1, NozzleRow};
use crate::query::{main_di_tn, AssemblyQuery};
use crate::schema::Document;
use crate::topology;
use serde_json::{json, Value};
use std::f64::consts::PI;

/// 纯函数生成管口表（附带壳体外/内表面展开弧长）。
pub fn build_nozzle_table(doc: &Document) -> Value {
    let mut rows: Vec<NozzleRow> = Vec::new();
    let q = AssemblyQuery::from_doc(doc);
    if let Some(a) = q.assembly() {
        let slots = q.slots();
        for att in q.attachments_by_kinds(&["nozzle_manhole", "sight_glass", "level_gauge"]) {
            let pid = att.parent_id.as_deref().unwrap_or("");
            let parent = q.find_main(pid);
            let (di, tn) = parent.map(main_di_tn).unwrap_or((0.0, 0.0));
            let ro = di * 0.5 + tn;
            let ri = di * 0.5;

            let tag = att
                .params
                .get("tag")
                .and_then(|v| v.as_str())
                .unwrap_or(&att.id)
                .to_string();
            let purpose = att
                .params
                .get("purpose")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let dn = att.params.get("dn").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let series = att
                .params
                .get("pipe_series")
                .and_then(|v| v.as_str())
                .unwrap_or("A")
                .to_string();
            let od = att
                .params
                .get("pipe_od_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(dn);
            let wall = att
                .params
                .get("pipe_thickness_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let flg_std = att
                .params
                .get("flange_standard")
                .or_else(|| att.params.get("standard"))
                .and_then(|v| v.as_str())
                .unwrap_or("HG/T 20592-2009")
                .to_string();
            let rating = att
                .params
                .get("pressure_rating")
                .and_then(|v| v.as_str())
                .unwrap_or("PN16")
                .to_string();
            let flg_type = att
                .params
                .get("flange_type")
                .and_then(|v| v.as_str())
                .unwrap_or("WN")
                .to_string();
            let facing = att
                .params
                .get("facing")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| {
                    if att.params.get("standard").is_some() {
                        crate::standards::manhole::default_manhole_facing(&flg_std, &rating)
                            .to_string()
                    } else {
                        "RF".to_string()
                    }
                });
            let angle_deg = att
                .params
                .get("angle_deg")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let axial_mm = topology::attachment_target_in_assembly(
                &a.orientation,
                att,
                &a.main_components,
                &slots,
                &a.origin_mm,
            )
            .or_else(|| att.params.get("abs_x_mm").and_then(|v| v.as_f64()))
            .unwrap_or(0.0);
            let projection_mm = att
                .params
                .get("projection_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let inner_protrusion_mm = att
                .params
                .get("inner_protrusion_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let rad = angle_deg.rem_euclid(360.0) * PI / 180.0;
            let outer_arc_mm = round1(ro * rad);
            let inner_arc_mm = round1(ri * rad);
            let opening_status = match att.params.get("opening").and_then(|v| v.as_str()) {
                Some("cut") => "已开孔",
                Some("pending") => "开孔待补",
                _ => "贴合未开孔",
            }
            .to_string();
            let material = att
                .params
                .get("material")
                .and_then(|v| v.as_str())
                .unwrap_or("S30408")
                .to_string();

            rows.push(NozzleRow {
                tag,
                purpose,
                dn,
                pipe_series: series,
                pipe_spec: format!("Ø{od:.1}×{wall:.1}"),
                flange_standard: flg_std,
                pressure_rating: rating,
                flange_type: flg_type,
                facing,
                parent_id: pid.to_string(),
                axial_mm: round1(axial_mm),
                angle_deg: round1(angle_deg),
                projection_mm: round1(projection_mm),
                inner_protrusion_mm: round1(inner_protrusion_mm),
                outer_arc_mm,
                inner_arc_mm,
                opening_status,
                material,
            });
        }
    }

    let mut csv_lines = vec![
        "位号,用途,DN,系列,接管规格,法兰标准,压力等级,型式,密封面,父构件,轴向坐标(mm),方位角(°),外伸(mm),内伸(mm),外表面弧长(mm),内表面弧长(mm),开孔状态,材质".to_string(),
    ];
    let mut md_lines = vec![
        "| 位号 | DN | 接管规格 | 法兰与密封面 | 方位(°) | 轴向(mm) | 外伸(mm) | 外弧长(mm) | 内弧长(mm) | 材质 |".to_string(),
        "| :--- | ---: | :--- | :--- | ---: | ---: | ---: | ---: | ---: | :--- |".to_string(),
    ];
    for r in &rows {
        csv_lines.push(format!(
            "{},{},{:.0},{},{},{},{},{},{},{},{:.1},{:.1},{:.1},{:.1},{:.1},{:.1},{},{}",
            csv_escape(&r.tag),
            csv_escape(&r.purpose),
            r.dn,
            csv_escape(&r.pipe_series),
            csv_escape(&r.pipe_spec),
            csv_escape(&r.flange_standard),
            csv_escape(&r.pressure_rating),
            csv_escape(&r.flange_type),
            csv_escape(&r.facing),
            csv_escape(&r.parent_id),
            r.axial_mm,
            r.angle_deg,
            r.projection_mm,
            r.inner_protrusion_mm,
            r.outer_arc_mm,
            r.inner_arc_mm,
            csv_escape(&r.opening_status),
            csv_escape(&r.material),
        ));
        md_lines.push(format!(
            "| {} | DN{:.0} | {} | {} {} {} | {:.1}° | {:.1} | {:.1} | {:.1} | {:.1} | {} |",
            r.tag,
            r.dn,
            r.pipe_spec,
            r.flange_type,
            r.pressure_rating,
            r.facing,
            r.angle_deg,
            r.axial_mm,
            r.projection_mm,
            r.outer_arc_mm,
            r.inner_arc_mm,
            r.material,
        ));
    }

    json!({
        "ok": true,
        "vessel_tag": doc.tech_spec.vessel_tag,
        "vessel_name": doc.tech_spec.vessel_name,
        "nozzle_count": rows.len(),
        "rows": rows,
        "csv": csv_lines.join("\n"),
        "markdown": md_lines.join("\n"),
    })
}
