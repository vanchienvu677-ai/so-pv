//! `dialog@0.1` 动态表单联动（`dialog-provider::update-fields`）。
//!
//! 职责边界（与规划 v1.6/v1.7 一致）：
//! - 仅服务声明了 `dialog_hook: true` 的复杂选型表单；
//! - 纯只读：最多调用一次 `store::load()` 读取当前设备文档，绝不修改模型或存储；
//! - 返回按字段名索引的补丁对象（`visible` / `enabled` / `choices` / `default` / `value` / `hint`）。

mod common;
mod nozzle_flange;
mod shell_head;
mod support_equip;

use crate::craft::plugin::types::PluginError;
use crate::schema::Document;
use crate::store;
use nozzle_flange::{patch_manhole, patch_nozzle, patch_repad, patch_vessel_flange};
use serde_json::{json, Map, Value};
use shell_head::{
    patch_cone, patch_delete, patch_head_common, patch_init, patch_inspect, patch_shell,
    patch_tech_spec,
};
use support_equip::{
    patch_accessory, patch_agitator, patch_coil, patch_internal, patch_stiffener, patch_support,
    patch_tube_bundle, patch_vertical_support,
};

/// 纯函数分发器（便于无宿主单元测试）。
pub fn patch_fields(entry: &str, values: &Value, doc: Option<&Document>) -> Value {
    let map = match entry {
        "insert-shell" => patch_shell(values, doc),
        "insert-head" => {
            let ht = values
                .get("head_type")
                .and_then(|v| v.as_str())
                .unwrap_or("elliptical");
            patch_head_common(values, doc, ht.eq_ignore_ascii_case("flat"))
        }
        "insert-cone" => patch_cone(values, doc),
        "insert-nozzle" => patch_nozzle(values, doc),
        "insert-manhole" => patch_manhole(values, doc),
        "insert-vessel-flange" => patch_vessel_flange(values, doc),
        "insert-repad" => patch_repad(values, doc),
        "insert-support" => {
            let st = values
                .get("support_type")
                .and_then(|v| v.as_str())
                .unwrap_or("saddle");
            if st.eq_ignore_ascii_case("saddle") {
                patch_support(values, doc)
            } else {
                patch_vertical_support(values, doc)
            }
        }
        "insert-tube-bundle" => patch_tube_bundle(values, doc),
        "insert-accessory" => patch_accessory(values, doc),
        "insert-internal" => patch_internal(values, doc),
        "insert-stiffener" => patch_stiffener(values, doc),
        "insert-coil" => patch_coil(values, doc),
        "insert-agitator" => patch_agitator(values, doc),
        "pv-tech-spec" => patch_tech_spec(values, doc),
        "pv-init" => patch_init(values, doc),
        "pv-delete" => patch_delete(values, doc),
        "pv-inspect" => patch_inspect(values, doc),
        _ => Map::new(),
    };
    Value::Object(map)
}

/// `dialog-provider::update-fields` 运行时入口。
pub fn update_fields(entry: &str, raw_values: &str) -> Result<String, PluginError> {
    let values: Value = if raw_values.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(raw_values).unwrap_or_else(|_| json!({}))
    };
    let doc = store::load().ok().and_then(|s| s.document);
    let reply = patch_fields(entry, &values, doc.as_ref());
    Ok(reply.to_string())
}

#[cfg(test)]
mod tests {
    use super::patch_fields;
    use crate::schema::{Attachment, Document, MainComponent};
    use serde_json::{json, Map};

    fn sample_doc() -> Document {
        let mut doc = Document::default();
        doc.assembly_mut().main_components.push(MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "SHELL_DN1600_c1".into(),
            params: json!({
                "diameter_basis": "ID",
                "diameter_mm": 1600.0,
                "nominal_thickness_mm": 12.0,
                "length_mm": 4000.0,
                "material": "Q345R"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        doc.assembly_mut().main_components.push(MainComponent {
            id: "head_1".into(),
            kind: "elliptical_head".into(),
            component: "HEAD_EHA_DN1600_c2".into(),
            params: json!({
                "diameter_basis": "ID",
                "diameter_mm": 1600.0,
                "nominal_thickness_mm": 12.0,
                "direction": "+X"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        doc.assembly_mut().attachments.push(Attachment {
            id: "nozzle_1".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("shell_1".into()),
            component: Some("NOZZLE_N1_DN100".into()),
            params: json!({ "tag": "N1", "dn": 100.0 })
                .as_object()
                .cloned()
                .unwrap(),
            extra: Map::new(),
        });
        doc
    }

    #[test]
    fn nozzle_switches_rating_choices_and_head_visibility() {
        let doc = sample_doc();
        let p = patch_fields(
            "insert-nozzle",
            &json!({
                "parent_id": "head_1",
                "dn": 100,
                "flange_standard": "HG/T 20615-2009",
                "pressure_rating": "PN16",
                "with_flange": true
            }),
            Some(&doc),
        );
        assert_eq!(p["radial_offset_mm"]["visible"], json!(true));
        assert_eq!(p["axial_pos_mm"]["visible"], json!(false));
        assert_eq!(p["pressure_rating"]["value"], json!("Class 150"));
        assert_eq!(p["with_gusset"]["visible"], json!(false));
        assert!(p["pipe_od_mm"]["hint"].as_str().unwrap().contains("114.3"));
        assert!(p["with_flange"]["hint"].as_str().unwrap().contains("230"));
    }

    #[test]
    fn repad_hides_position_when_bound_to_nozzle_and_shows_d2_hint() {
        let doc = sample_doc();
        let p = patch_fields(
            "insert-repad",
            &json!({ "parent_id": "shell_1", "nozzle_tag": "N1" }),
            Some(&doc),
        );
        assert_eq!(p["angle_deg"]["visible"], json!(false));
        assert_eq!(p["axial_pos_mm"]["visible"], json!(false));
        assert!(p["repad_od_mm"]["hint"].as_str().unwrap().contains("200"));
    }

    #[test]
    fn vessel_flange_and_support_emit_catalog_hints() {
        let doc = sample_doc();
        let vf = patch_fields(
            "insert-vessel-flange",
            &json!({ "parent_id": "shell_1", "standard": "NB/T 47023-2012", "pressure_mpa": 1.6 }),
            Some(&doc),
        );
        assert_eq!(vf["dn"]["default"], json!(1600.0));
        assert!(vf["dn"]["hint"].as_str().unwrap().contains("命中"));

        let sup = patch_fields(
            "insert-support",
            &json!({ "parent_id": "shell_1", "saddle_type": "BI" }),
            Some(&doc),
        );
        let sup_hint = sup["a_mm"]["hint"].as_str().unwrap();
        assert!(sup_hint.contains("400"));
        assert!(sup_hint.contains("H=1072"));
    }

    #[test]
    fn manhole_dialog_filters_dn_and_rating_by_standard() {
        let doc = sample_doc();
        let hh = patch_fields(
            "insert-manhole",
            &json!({
                "parent_id": "shell_1",
                "standard": "HG/T 21529-2014",
                "dn": 500,
                "pressure_rating": "PN16"
            }),
            Some(&doc),
        );
        assert_eq!(hh["dn"]["choices"], json!([150.0, 250.0]));
        assert_eq!(hh["dn"]["value"], json!(150.0));
        assert_eq!(hh["pressure_rating"]["choices"], json!(["PN6"]));
        assert_eq!(hh["pressure_rating"]["value"], json!("PN6"));
        assert_eq!(hh["facing"]["visible"], json!(false));
        assert_eq!(hh["with_davit"]["visible"], json!(false));
        assert_eq!(hh["tag"]["value"], json!("H1"));

        let mfm_mh = patch_fields(
            "insert-manhole",
            &json!({
                "parent_id": "shell_1",
                "standard": "HG/T 21518-2014",
                "dn": 500,
                "pressure_rating": "PN16",
                "facing": "MFM"
            }),
            Some(&doc),
        );
        assert_eq!(mfm_mh["facing"]["visible"], json!(true));
        assert!(mfm_mh["facing"]["hint"].as_str().unwrap().contains("-3.5"));
        assert!(mfm_mh["projection_mm"]["hint"].as_str().unwrap().contains("MFM"));

        let vf_mh = patch_fields(
            "insert-manhole",
            &json!({
                "parent_id": "shell_1",
                "standard": "NB/T 47021-2012",
                "dn": 500,
                "pressure_rating": "PN40"
            }),
            Some(&doc),
        );
        assert_eq!(
            vf_mh["pressure_rating"]["choices"],
            json!(["PN2.5", "PN6", "PN10", "PN16"])
        );
        assert_eq!(vf_mh["pressure_rating"]["value"], json!("PN2.5"));
        assert_eq!(vf_mh["with_davit"]["visible"], json!(true));
    }

    #[test]
    fn tech_spec_prefills_saved_chamber_and_emits_tsg21_hint() {
        use crate::schema::Chamber;
        let mut doc = sample_doc();
        doc.tech_spec.vessel_tag = "V-101".into();
        doc.tech_spec.vessel_name = "原料缓冲罐".into();
        doc.tech_spec.chambers.push(Chamber {
            id: "ch_1".into(),
            name: "主腔".into(),
            vessel_category: "II".into(),
            design_pressure_mpa: Some(1.6),
            work_pressure_mpa: Some(1.4),
            design_temp_c: Some(120.0),
            medium: Some("空气".into()),
            medium_group: Some("second".into()),
            toxicity_hazard: Some("mild".into()),
            corrosion_allowance_mm: Some(2.0),
            weld_efficiency: Some(0.85),
            ndt_method: Some("RT".into()),
            ndt_ratio_pct: Some(20.0),
            ndt_grade: Some("III".into()),
            pwht: Some(false),
            test_medium: Some("water".into()),
            test_position: Some("horizontal".into()),
            test_pressure_mpa: Some(2.0),
            extra: Map::new(),
        });

        let p = patch_fields("pv-tech-spec", &json!({}), Some(&doc));
        assert_eq!(p["vessel_tag"]["value"], json!("V-101"));
        assert_eq!(p["chamber_id"]["default"], json!("ch_1"));
        assert_eq!(p["chamber_id"]["value"], json!("ch_1"));
        assert!(p["chamber_id"]["hint"].as_str().unwrap().contains("ch_1"));
        assert_eq!(p["design_pressure_mpa"]["value"], json!(1.6));
        assert_eq!(p["vessel_category_override"]["visible"], json!(false));
        assert!(p["vessel_category_mode"]["hint"]
            .as_str()
            .unwrap()
            .contains("第Ⅱ类"));

        let ov = patch_fields(
            "pv-tech-spec",
            &json!({ "vessel_category_mode": "override" }),
            Some(&doc),
        );
        assert_eq!(ov["vessel_category_override"]["visible"], json!(true));
        assert_eq!(
            ov["vessel_category_override_reason"]["visible"],
            json!(true)
        );
    }

    #[test]
    fn tube_bundle_and_vertical_support_emit_gb151_and_nbt47065_hints() {
        let doc = sample_doc();
        let tb = patch_fields(
            "insert-tube-bundle",
            &json!({ "tube_od_mm": 25 }),
            Some(&doc),
        );
        assert_eq!(tb["parent_id"]["default"], json!("shell_1"));
        assert_eq!(tb["tube_pitch_mm"]["default"], json!(32.0));
        assert!(tb["baffle_thickness_mm"]["hint"]
            .as_str()
            .unwrap()
            .contains("最小折流板厚"));

        let vs = patch_fields(
            "insert-support",
            &json!({ "support_type": "rigid_ring", "ring_series": "A" }),
            Some(&doc),
        );
        assert_eq!(vs["parent_id"]["default"], json!("shell_1"));
        assert!(vs["ring_series"]["hint"]
            .as_str()
            .unwrap()
            .contains("NB/T 47065.5"));

        let vp = patch_fields(
            "insert-nozzle",
            &json!({ "target_body": [{ "name": "HEAD_EHA_DN1600_c2" }] }),
            Some(&doc),
        );
        assert_eq!(vp["parent_id"]["value"], json!("head_1"));
        assert_eq!(vp["radial_offset_mm"]["visible"], json!(true));
    }

    #[test]
    fn delete_and_init_dialogs_emit_dynamic_choices_and_safety_guards() {
        let doc = sample_doc();

        // pv-delete：选中带挂靠管口的 shell_1 时显示级联确认与下拉列表
        let del_main = patch_fields("pv-delete", &json!({ "id": "shell_1" }), Some(&doc));
        assert_eq!(
            del_main["id"]["choices"],
            json!(["shell_1", "head_1", "nozzle_1"])
        );
        assert_eq!(del_main["cascade_attachments"]["visible"], json!(true));

        // pv-delete：选中附属件 nozzle_1 时隐藏级联确认
        let del_att = patch_fields("pv-delete", &json!({ "id": "nozzle_1" }), Some(&doc));
        assert_eq!(del_att["cascade_attachments"]["visible"], json!(false));

        // pv-init：布置型式未变更时隐藏 confirm_rotate；切换为 vertical 时显示并附带警告提示
        let init_same = patch_fields("pv-init", &json!({ "orientation": "horizontal" }), Some(&doc));
        assert_eq!(init_same["confirm_rotate"]["visible"], json!(false));
        let init_switch = patch_fields("pv-init", &json!({ "orientation": "vertical" }), Some(&doc));
        assert_eq!(init_switch["confirm_rotate"]["visible"], json!(true));
        assert!(init_switch["confirm_rotate"]["hint"]
            .as_str()
            .unwrap()
            .contains("-90°"));
    }

    #[test]
    fn cone_manhole_internal_and_parent_choices_follow_engineering_guards() {
        let doc = sample_doc();

        // 1) insert-cone 不覆盖用户已手动修改的 large_diameter_mm
        let cone_manual = patch_fields(
            "insert-cone",
            &json!({ "large_diameter_mm": 1200.0 }),
            Some(&doc),
        );
        assert!(cone_manual["large_diameter_mm"].get("value").is_none());
        assert_eq!(cone_manual["large_diameter_mm"]["default"], json!(1600.0));

        // 2) insert-manhole：HG/T 21518 DN600 过滤掉无效压力等级（PN63 仅覆盖 DN400）；HG/T 21515 隐藏吊柱
        let mh_600 = patch_fields(
            "insert-manhole",
            &json!({
                "parent_id": "shell_1",
                "standard": "HG/T 21518-2014",
                "dn": 600,
                "pressure_rating": "PN63"
            }),
            Some(&doc),
        );
        let choices = mh_600["pressure_rating"]["choices"].as_array().unwrap();
        assert!(!choices.contains(&json!("PN63")));
        assert!(choices.contains(&json!("PN40")));

        let mh_21515 = patch_fields(
            "insert-manhole",
            &json!({ "parent_id": "shell_1", "standard": "HG/T 21515-2014", "dn": 450 }),
            Some(&doc),
        );
        assert_eq!(mh_21515["with_davit"]["visible"], json!(false));

        // 3) insert-internal：搪玻璃衬里禁止开壳体通气孔，自动隐藏并置 false
        let lining = patch_fields(
            "insert-internal",
            &json!({
                "parent_id": "shell_1",
                "internal_type": "lining",
                "lining_material": "GLASS"
            }),
            Some(&doc),
        );
        assert_eq!(lining["with_vent_hole"]["visible"], json!(false));
        assert_eq!(lining["with_vent_hole"]["value"], json!(false));

        // 4) parent_id 自动输出下拉 choices
        let nz = patch_fields("insert-nozzle", &json!({}), Some(&doc));
        assert_eq!(nz["parent_id"]["choices"], json!(["shell_1", "head_1"]));
    }

    #[test]
    fn shell_edit_preview_and_nozzle_clearance_and_vertical_axial_ref() {
        let mut doc = sample_doc();
        doc.assembly_mut().attachments.push(Attachment {
            id: "lining_1".into(),
            kind: "lining".into(),
            parent_id: Some("shell_1".into()),
            component: Some("LINING_1".into()),
            params: json!({ "cover_nozzles": true, "cover_heads": true })
                .as_object()
                .cloned()
                .unwrap(),
            extra: Map::new(),
        });
        doc.assembly_mut().attachments.push(Attachment {
            id: "nozzle_2".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("shell_1".into()),
            component: Some("NOZZLE_N2_DN100".into()),
            params: json!({
                "tag": "N2",
                "dn": 100.0,
                "pipe_od_mm": 114.3,
                "angle_deg": 0.0,
                "axial_ref": "left_tl",
                "axial_pos_mm": 1000.0,
                "abs_x_mm": 1000.0
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });

        // 1) insert-shell 编辑模式下修改内径/长度/壁厚应给出级联影响预览提示
        let sh = patch_fields(
            "insert-shell",
            &json!({
                "edit_id": "shell_1",
                "diameter_mm": 1800.0,
                "length_mm": 4500.0,
                "nominal_thickness_mm": 16.0
            }),
            Some(&doc),
        );
        assert!(sh["diameter_mm"]["hint"]
            .as_str()
            .unwrap()
            .contains("级联更新"));
        assert!(sh["length_mm"]["hint"]
            .as_str()
            .unwrap()
            .contains("联动重算"));
        assert!(sh["nominal_thickness_mm"]["hint"]
            .as_str()
            .unwrap()
            .contains("原位改壁厚"));

        // 2) insert-nozzle 距环焊缝过近（50mm < max(3*12, 100)=100mm）应发出告警
        let nz_close = patch_fields(
            "insert-nozzle",
            &json!({
                "parent_id": "shell_1",
                "dn": 100.0,
                "angle_deg": 0.0,
                "axial_ref": "left_tl",
                "axial_pos_mm": 50.0
            }),
            Some(&doc),
        );
        assert!(nz_close["axial_pos_mm"]["hint"]
            .as_str()
            .unwrap()
            .contains("环焊缝"));

        // 3) 立式容器下 axial_ref 应给出下/上切线标高语义提示
        doc.assembly_mut().orientation = "vertical".into();
        let nz_vert = patch_fields(
            "insert-nozzle",
            &json!({ "parent_id": "shell_1", "dn": 100.0 }),
            Some(&doc),
        );
        assert!(nz_vert["axial_ref"]["hint"]
            .as_str()
            .unwrap()
            .contains("下切线"));
    }

    #[test]
    fn patch_inspect_offers_target_row_choices_without_inline_row_patch() {
        let doc = sample_doc();
        let p = patch_fields("pv-inspect", &json!({}), Some(&doc));
        assert!(p.get("row").is_none());
        assert_eq!(
            p["target_row"]["choices"],
            json!(["ap_1", "shell_1", "head_1", "nozzle_1"])
        );
        assert_eq!(p["target_row"]["default"], json!("shell_1"));
        assert!(p["target_row"]["hint"]
            .as_str()
            .unwrap()
            .contains("shell_1"));

        // 面板 select/press 事件携带 row（可为 null）时仍按有效行回显当前选中
        let p_sel = patch_fields(
            "pv-inspect",
            &json!({
                "panel": "vessel",
                "event": "select",
                "path": "/nozzles",
                "row": "nozzle_1",
                "value": null
            }),
            Some(&doc),
        );
        assert_eq!(p_sel["target_row"]["default"], json!("shell_1"));
        assert!(p_sel["target_row"]["hint"]
            .as_str()
            .unwrap()
            .contains("nozzle_1"));

        let p_null = patch_fields(
            "pv-inspect",
            &json!({
                "panel": "vessel",
                "event": "press",
                "path": "pv-inspect",
                "row": null,
                "value": null
            }),
            Some(&doc),
        );
        assert_eq!(p_null["target_row"]["default"], json!("shell_1"));
    }

    #[test]
    fn patch_delete_prefers_panel_row_and_falls_back_when_invalid() {
        let doc = sample_doc();
        let p = patch_fields("pv-delete", &json!({ "row": "nozzle_1" }), Some(&doc));
        assert_eq!(p["id"]["default"], json!("nozzle_1"));
        assert_eq!(p["id"]["value"], json!("nozzle_1"));
        assert!(p["id"]["hint"].as_str().unwrap().contains("附属件"));
        assert_eq!(p["cascade_attachments"]["visible"], json!(false));

        let p_invalid = patch_fields("pv-delete", &json!({ "row": "ghost_9" }), Some(&doc));
        assert_eq!(p_invalid["id"]["default"], json!("nozzle_1"));
    }

    #[test]
    fn manifest_schemas_support_host_hook_choices_and_panel_events() {
        let raw = include_str!("../../../plugin.json");
        let manifest: serde_json::Value = serde_json::from_str(raw).unwrap();
        let consts: Vec<&str> = manifest["$defs"]["pressure_rating"]["oneOf"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["const"].as_str().unwrap())
            .collect();
        assert_eq!(
            consts,
            vec![
                "PN6",
                "PN10",
                "PN16",
                "PN25",
                "PN40",
                "PN63",
                "PN100",
                "PN160",
                "Class 150",
                "Class 300",
                "Class 600",
                "Class 900",
                "Class 1500",
                "Class 2500"
            ]
        );

        let entry = |name: &str| {
            manifest["runtime"]["entries"]
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e["name"] == name)
                .unwrap()
                .clone()
        };
        let inspect = entry("pv-inspect");
        assert_eq!(inspect["effect"], json!("edit"));
        assert_eq!(inspect["dialog_hook"], json!(true));
        let inspect_schema = &inspect["input_schema"];
        assert_eq!(inspect_schema["additionalProperties"], json!(true));
        let row_types: Vec<&str> = inspect_schema["properties"]["row"]["type"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t.as_str().unwrap())
            .collect();
        assert!(row_types.contains(&"string") && row_types.contains(&"null"));
        assert_eq!(
            inspect_schema["properties"]["target_row"]["x-solidcraft-choices"],
            json!("hook")
        );
        for name in ["pv-init", "pv-tech-spec", "pv-delete"] {
            let schema = &entry(name)["input_schema"];
            assert_eq!(schema["additionalProperties"], json!(true), "{name}");
        }
    }
}
