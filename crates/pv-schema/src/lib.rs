//! `storage@0.1` Schema v2 共享文档模型（供 `so-pv` 与 `so-pv-export` 共用）。
//!
//! 设计约束（来自规划 v1.6 第四章）：
//! - 数组只存在于存储层，绝不作为表单字段；
//! - 焊缝不存坐标，只存"哪两件之间 / 哪个构件的哪个方位"，位置在建模时派生；
//! - 容器类别由插件计算，`vessel_category_source` 记录来源，人工覆盖必须带理由；
//! - 未知字段一律保留（`extra`），保证旧插件/新插件交叉打开时不丢数据。

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeSet;

pub const SCHEMA_VERSION: u32 = 2;
pub const DATA_FORMAT: u32 = 2;

fn default_schema_version() -> u32 {
    SCHEMA_VERSION
}

fn default_assembly_id() -> String {
    "ap_1".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Document {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub data_revision: u64,
    #[serde(default)]
    pub tech_spec: TechSpec,
    #[serde(default)]
    pub angle_convention: AngleConvention,
    #[serde(default)]
    pub assemblies: Vec<Assembly>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            data_revision: 0,
            tech_spec: TechSpec::default(),
            angle_convention: AngleConvention::default(),
            assemblies: vec![Assembly::default()],
            extra: Map::new(),
        }
    }
}

impl Document {
    pub fn assembly(&self) -> Option<&Assembly> {
        self.assemblies.first()
    }

    pub fn assembly_mut(&mut self) -> &mut Assembly {
        if self.assemblies.is_empty() {
            self.assemblies.push(Assembly::default());
        }
        &mut self.assemblies[0]
    }

    /// 生成文档内唯一 ID（前缀 + 序号）。重写版不使用组件 ID 当业务主键，
    /// 避免用户重命名或重建组件后身份漂移。
    pub fn next_id(&self, prefix: &str) -> String {
        let mut used: BTreeSet<&str> = BTreeSet::new();
        if let Some(a) = self.assembly() {
            for c in &a.main_components {
                used.insert(c.id.as_str());
            }
            for t in &a.attachments {
                used.insert(t.id.as_str());
            }
            for w in &a.welds {
                used.insert(w.id.as_str());
            }
        }
        let mut n = 1u32;
        loop {
            let candidate = format!("{prefix}_{n}");
            if !used.contains(candidate.as_str()) {
                return candidate;
            }
            n += 1;
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TechSpec {
    #[serde(default)]
    pub vessel_tag: String,
    #[serde(default)]
    pub vessel_name: String,
    #[serde(default = "default_design_code")]
    pub design_code: String,
    /// 容器类别 Ⅰ/Ⅱ/Ⅲ；由插件按介质分组 + (p, V) 查图推导，不手填。
    #[serde(default)]
    pub vessel_category: String,
    #[serde(default = "default_category_source")]
    pub vessel_category_source: String,
    #[serde(default)]
    pub vessel_category_override_reason: Option<String>,
    #[serde(default)]
    pub design_life_years: Option<u32>,
    #[serde(default)]
    pub insulation_thickness_mm: Option<f64>,
    #[serde(default)]
    pub drawing_no: Option<String>,
    #[serde(default)]
    pub revision: Option<String>,
    #[serde(default)]
    pub chambers: Vec<Chamber>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn default_design_code() -> String {
    "GB/T 150-2024".to_string()
}
fn default_category_source() -> String {
    "unset".to_string()
}

impl Default for TechSpec {
    fn default() -> Self {
        Self {
            vessel_tag: String::new(),
            vessel_name: "未命名设备".to_string(),
            design_code: default_design_code(),
            vessel_category: String::new(),
            vessel_category_source: default_category_source(),
            vessel_category_override_reason: None,
            design_life_years: None,
            insulation_thickness_mm: None,
            drawing_no: None,
            revision: None,
            chambers: Vec::new(),
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Chamber {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub vessel_category: String,
    #[serde(default)]
    pub design_pressure_mpa: Option<f64>,
    #[serde(default)]
    pub work_pressure_mpa: Option<f64>,
    #[serde(default)]
    pub design_temp_c: Option<f64>,
    #[serde(default)]
    pub medium: Option<String>,
    /// TSG 21 附件 A 介质分组：first / second。
    #[serde(default)]
    pub medium_group: Option<String>,
    /// 毒性危害程度：extreme / high / moderate / mild。
    #[serde(default)]
    pub toxicity_hazard: Option<String>,
    #[serde(default)]
    pub corrosion_allowance_mm: Option<f64>,
    #[serde(default)]
    pub weld_efficiency: Option<f64>,
    #[serde(default)]
    pub ndt_method: Option<String>,
    #[serde(default)]
    pub ndt_ratio_pct: Option<f64>,
    #[serde(default)]
    pub ndt_grade: Option<String>,
    #[serde(default)]
    pub pwht: Option<bool>,
    #[serde(default)]
    pub test_medium: Option<String>,
    #[serde(default)]
    pub test_position: Option<String>,
    #[serde(default)]
    pub test_pressure_mpa: Option<f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AngleConvention {
    #[serde(default = "one")]
    pub version: u32,
    #[serde(default)]
    pub horizontal: AxisRule,
    #[serde(default)]
    pub vertical: AxisRule,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn one() -> u32 {
    1
}

impl Default for AngleConvention {
    fn default() -> Self {
        Self {
            version: 1,
            horizontal: AxisRule {
                view_along_axis: "+X".into(),
                zero_axis: "+Y".into(),
                rotation: "cw".into(),
            },
            vertical: AxisRule {
                view_along_axis: "-Z".into(),
                zero_axis: "+Y".into(),
                rotation: "cw".into(),
            },
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct AxisRule {
    #[serde(default)]
    pub view_along_axis: String,
    #[serde(default)]
    pub zero_axis: String,
    #[serde(default)]
    pub rotation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Assembly {
    #[serde(default = "default_assembly_id")]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "horizontal")]
    pub orientation: String,
    #[serde(default = "left_tl")]
    pub axial_datum: String,
    #[serde(default)]
    pub elevation_datum: Option<String>,
    #[serde(default)]
    pub origin_mm: [f64; 3],
    #[serde(default)]
    pub main_components: Vec<MainComponent>,
    #[serde(default)]
    pub welds: Vec<Weld>,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn horizontal() -> String {
    "horizontal".into()
}
fn left_tl() -> String {
    "left_tl".into()
}

impl Default for Assembly {
    fn default() -> Self {
        Self {
            id: default_assembly_id(),
            name: "主设备".into(),
            orientation: horizontal(),
            axial_datum: left_tl(),
            elevation_datum: None,
            origin_mm: [0.0, 0.0, 0.0],
            main_components: Vec::new(),
            welds: Vec::new(),
            attachments: Vec::new(),
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MainComponent {
    pub id: String,
    #[serde(rename = "type", alias = "kind")]
    pub kind: String,
    #[serde(default)]
    pub component: String,
    #[serde(default)]
    pub params: Map<String, Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Attachment {
    pub id: String,
    #[serde(rename = "type", alias = "kind")]
    pub kind: String,
    /// null 表示整机级附件（铭牌、接地板），不挂靠具体主构件。
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub component: Option<String>,
    #[serde(default)]
    pub params: Map<String, Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Weld {
    pub id: String,
    /// girth / longitudinal / nozzle
    pub kind: String,
    #[serde(default)]
    pub joint: Option<Vec<String>>,
    #[serde(default)]
    pub component_id: Option<String>,
    #[serde(default)]
    pub attachment_id: Option<String>,
    #[serde(default)]
    pub angle_deg: Option<f64>,
    #[serde(default)]
    pub detection_ratio_pct: Option<f64>,
    #[serde(default)]
    pub grade: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn preserves_unknown_fields_across_round_trip() {
        let raw = json!({
            "schema_version": 2,
            "data_revision": 4,
            "future_doc_flag": true,
            "tech_spec": {
                "vessel_tag": "V-101",
                "future_spec_note": "kept"
            },
            "assemblies": [{
                "id": "ap_1",
                "orientation": "vertical",
                "main_components": [{
                    "id": "shell_1",
                    "type": "shell",
                    "component": "SHELL_1",
                    "params": { "diameter_mm": 1600.0 },
                    "future_comp_tag": 42
                }],
                "attachments": [{
                    "id": "nozzle_1",
                    "kind": "nozzle_manhole",
                    "parent_id": "shell_1",
                    "params": { "dn": 100.0 },
                    "future_att_tag": "x"
                }]
            }]
        });

        let doc: Document = serde_json::from_value(raw).unwrap();
        assert_eq!(doc.data_revision, 4);
        assert_eq!(doc.extra.get("future_doc_flag"), Some(&json!(true)));
        assert_eq!(
            doc.tech_spec.extra.get("future_spec_note"),
            Some(&json!("kept"))
        );
        let a = doc.assembly().unwrap();
        assert_eq!(a.orientation, "vertical");
        assert_eq!(a.main_components[0].kind, "shell");
        assert_eq!(
            a.main_components[0].extra.get("future_comp_tag"),
            Some(&json!(42))
        );
        assert_eq!(a.attachments[0].kind, "nozzle_manhole");
        assert_eq!(
            a.attachments[0].extra.get("future_att_tag"),
            Some(&json!("x"))
        );

        let re_encoded = serde_json::to_value(&doc).unwrap();
        assert_eq!(re_encoded["future_doc_flag"], json!(true));
        assert_eq!(re_encoded["tech_spec"]["future_spec_note"], json!("kept"));
        assert_eq!(re_encoded["assemblies"][0]["main_components"][0]["future_comp_tag"], json!(42));
    }

    #[test]
    fn next_id_skips_existing_ids_across_all_collections() {
        let mut doc = Document::default();
        let a = doc.assembly_mut();
        a.main_components.push(MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "S1".into(),
            params: Map::new(),
            extra: Map::new(),
        });
        a.attachments.push(Attachment {
            id: "shell_2".into(),
            kind: "shell".into(),
            parent_id: None,
            component: None,
            params: Map::new(),
            extra: Map::new(),
        });
        a.welds.push(Weld {
            id: "shell_3".into(),
            kind: "girth".into(),
            joint: None,
            component_id: None,
            attachment_id: None,
            angle_deg: None,
            detection_ratio_pct: None,
            grade: None,
            extra: Map::new(),
        });
        assert_eq!(doc.next_id("shell"), "shell_4");
    }
}
