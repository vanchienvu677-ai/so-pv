//! 工程交付清单子系统（BOM / 管口表 / 2D 工程图三表合一）。

mod bom;
mod deliverables;
mod drawing_sheet;
mod format;
mod nozzle_table;

#[cfg(test)]
pub use bom::build_bom;
pub use deliverables::{run_labels, run_print_pack, run_quote};
pub use drawing_sheet::{run_bom, run_drawing_sheet, run_nozzle_table};
#[cfg(test)]
pub use nozzle_table::build_nozzle_table;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{Attachment, Document, MainComponent};
    use serde_json::{json, Map};

    fn sample_doc() -> Document {
        let mut doc = Document::default();
        doc.tech_spec.vessel_tag = "V-201".into();
        doc.tech_spec.vessel_name = "缓冲罐".into();
        doc.tech_spec.vessel_category = "II".into();
        let a = doc.assembly_mut();
        a.main_components.push(MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "SHELL_1".into(),
            params: json!({
                "diameter_basis": "ID",
                "diameter_mm": 2000.0,
                "nominal_thickness_mm": 10.0,
                "length_mm": 4000.0,
                "material": "Q345R"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        a.attachments.push(Attachment {
            id: "n1".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("shell_1".into()),
            component: Some("N1".into()),
            params: json!({
                "tag": "N1",
                "dn": 100.0,
                "pipe_series": "A",
                "pipe_od_mm": 114.3,
                "pipe_thickness_mm": 6.0,
                "flange_standard": "HG/T 20615-2009",
                "pressure_rating": "Class 150",
                "flange_type": "WN",
                "facing": "RF",
                "flange_od_mm": 230.0,
                "flange_thickness_mm": 23.9,
                "angle_deg": 90.0,
                "axial_pos_mm": 1500.0,
                "axial_ref": "left_tl",
                "projection_mm": 250.0,
                "material": "S30408"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        doc
    }

    #[test]
    fn bom_includes_neutral_blank_and_class_inch_fasteners() {
        let doc = sample_doc();
        let bom = build_bom(&doc, true);
        assert_eq!(bom["ok"], json!(true));
        let csv = bom["csv"].as_str().unwrap();
        assert!(csv.contains("中性层"));
        assert!(csv.contains("ASTM A193 B7"));
        assert!(csv.contains("HG/T 20631-2009"));
        assert!(bom["total_metal_kg"].as_f64().unwrap() > 1900.0);
    }

    #[test]
    fn nozzle_table_computes_outer_and_inner_arc_lengths() {
        let doc = sample_doc();
        let tbl = build_nozzle_table(&doc);
        assert_eq!(tbl["nozzle_count"], json!(1));
        let row = &tbl["rows"][0];
        assert!((row["outer_arc_mm"].as_f64().unwrap() - 1586.5).abs() < 0.2);
        assert!((row["inner_arc_mm"].as_f64().unwrap() - 1570.8).abs() < 0.2);
    }

    #[test]
    fn bom_uses_large_diameter_for_cone_spec() {
        let mut doc = sample_doc();
        doc.assembly_mut().main_components.push(MainComponent {
            id: "cone_1".into(),
            kind: "cone".into(),
            component: "CONE_1".into(),
            params: json!({
                "diameter_basis": "ID",
                "large_diameter_mm": 2500.0,
                "small_diameter_mm": 1500.0,
                "nominal_thickness_mm": 14.0,
                "length_mm": 931.0,
                "is_knuckled": false,
                "material": "Q345R"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        let bom = build_bom(&doc, false);
        let csv = bom["csv"].as_str().unwrap();
        assert!(csv.contains("DN2500×14"), "锥段 BOM 规格应含 DN2500×14，实得：{csv}");
        assert!(!csv.contains("DN0×14"), "锥段 BOM 规格不应再出现 DN0");
    }
}
