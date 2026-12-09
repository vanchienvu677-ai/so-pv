//! 统一只读查询层（`AssemblyQuery`）。
//!
//! 集中收敛 `dialogs`、`reports`、`panel`、`interference` 等模块重复实现的：
//! - `Document` / `Assembly` 遍历与主构件/附件筛选；
//! - `Di` / `tn` 换算与壳体总长统计；
//! - 设计压力极值提取与 PN / Class 推荐等级；
//! - 位号自动递增与封头端面检查。

use crate::mass;
use crate::schema::{Assembly, Attachment, Document, MainComponent};
use crate::topology;

pub fn is_head_kind(kind: &str) -> bool {
    matches!(
        kind,
        "elliptical_head" | "spherical_head" | "dished_head" | "flat_head"
    )
}

pub fn main_di_tn(c: &MainComponent) -> (f64, f64) {
    mass::main_di_tn(c)
}

pub fn main_di_mm(c: &MainComponent) -> f64 {
    main_di_tn(c).0
}

pub fn recommended_pn_rating(p_mpa: f64) -> &'static str {
    if p_mpa <= 0.6 {
        "PN6"
    } else if p_mpa <= 1.0 {
        "PN10"
    } else if p_mpa <= 1.6 {
        "PN16"
    } else if p_mpa <= 2.5 {
        "PN25"
    } else if p_mpa <= 4.0 {
        "PN40"
    } else if p_mpa <= 6.3 {
        "PN63"
    } else if p_mpa <= 10.0 {
        "PN100"
    } else {
        "PN160"
    }
}

pub fn recommended_class_rating(p_mpa: f64) -> &'static str {
    if p_mpa <= 1.6 {
        "Class 150"
    } else if p_mpa <= 4.0 {
        "Class 300"
    } else if p_mpa <= 10.0 {
        "Class 600"
    } else if p_mpa <= 15.0 {
        "Class 900"
    } else {
        "Class 1500"
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AssemblyQuery<'a> {
    doc: Option<&'a Document>,
}

impl<'a> AssemblyQuery<'a> {
    pub fn new(doc: Option<&'a Document>) -> Self {
        Self { doc }
    }

    pub fn from_doc(doc: &'a Document) -> Self {
        Self { doc: Some(doc) }
    }

    #[allow(dead_code)]
    pub fn doc(&self) -> Option<&'a Document> {
        self.doc
    }

    pub fn assembly(&self) -> Option<&'a Assembly> {
        self.doc.and_then(|d| d.assembly())
    }

    pub fn is_vertical(&self) -> bool {
        self.assembly()
            .map(|a| a.orientation.eq_ignore_ascii_case("vertical"))
            .unwrap_or(false)
    }

    pub fn main_components(&self) -> &'a [MainComponent] {
        self.assembly()
            .map(|a| a.main_components.as_slice())
            .unwrap_or(&[])
    }

    pub fn attachments(&self) -> &'a [Attachment] {
        self.assembly()
            .map(|a| a.attachments.as_slice())
            .unwrap_or(&[])
    }

    pub fn find_main(&self, id: &str) -> Option<&'a MainComponent> {
        self.main_components().iter().find(|c| c.id == id)
    }

    pub fn last_shell(&self) -> Option<&'a MainComponent> {
        self.main_components()
            .iter()
            .rev()
            .find(|c| c.kind == "shell")
    }

    pub fn last_shell_or_any(&self) -> Option<&'a MainComponent> {
        self.last_shell().or_else(|| self.main_components().last())
    }

    pub fn parent_choices(&self, allowed_kinds: &[&str]) -> Vec<&'a MainComponent> {
        self.main_components()
            .iter()
            .filter(|c| allowed_kinds.contains(&c.kind.as_str()))
            .collect()
    }

    pub fn attachments_by_kinds(&self, kinds: &[&str]) -> Vec<&'a Attachment> {
        self.attachments()
            .iter()
            .filter(|att| kinds.contains(&att.kind.as_str()))
            .collect()
    }

    pub fn total_shell_length_mm(&self) -> f64 {
        self.main_components()
            .iter()
            .filter(|c| c.kind == "shell")
            .filter_map(|c| c.params.get("length_mm").and_then(|v| v.as_f64()))
            .sum()
    }

    pub fn max_design_pressure_mpa(&self) -> Option<f64> {
        self.doc?
            .tech_spec
            .chambers
            .iter()
            .filter_map(|c| c.design_pressure_mpa)
            .filter(|p| p.is_finite() && *p > 0.0)
            .reduce(f64::max)
    }

    pub fn next_tag(&self, prefix: &str) -> String {
        let mut max_n: u32 = 0;
        for att in self.attachments() {
            if let Some(tag) = att.params.get("tag").and_then(|v| v.as_str()) {
                if let Some(rest) = tag.strip_prefix(prefix) {
                    if let Ok(n) = rest.parse::<u32>() {
                        max_n = max_n.max(n);
                    }
                }
            }
        }
        format!("{prefix}{}", max_n + 1)
    }

    pub fn has_head_direction(&self, left_neg_x: bool) -> bool {
        self.main_components().iter().any(|c| {
            is_head_kind(&c.kind)
                && c.params
                    .get("direction")
                    .and_then(|v| v.as_str())
                    .map(|s| {
                        if left_neg_x {
                            s.eq_ignore_ascii_case("-X")
                        } else {
                            !s.eq_ignore_ascii_case("-X")
                        }
                    })
                    .unwrap_or(!left_neg_x)
        })
    }

    pub fn slots(&self) -> Vec<topology::Slot> {
        self.assembly()
            .and_then(|a| topology::layout(&a.main_components).ok())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{Chamber, Document};
    use serde_json::{json, Map};

    #[test]
    fn query_extracts_parent_pressure_and_next_tag() {
        let mut doc = Document::default();
        doc.tech_spec.chambers.push(Chamber {
            id: "ch_1".into(),
            name: "主腔".into(),
            vessel_category: "II".into(),
            design_pressure_mpa: Some(2.4),
            work_pressure_mpa: None,
            design_temp_c: None,
            medium: None,
            medium_group: None,
            toxicity_hazard: None,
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
        });
        let a = doc.assembly_mut();
        a.main_components.push(MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "SHELL_1".into(),
            params: json!({
                "diameter_basis": "ID",
                "diameter_mm": 1600.0,
                "nominal_thickness_mm": 12.0,
                "length_mm": 3200.0
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        a.attachments.push(Attachment {
            id: "nozzle_1".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("shell_1".into()),
            component: Some("N1".into()),
            params: json!({ "tag": "N2" }).as_object().cloned().unwrap(),
            extra: Map::new(),
        });

        let q = AssemblyQuery::from_doc(&doc);
        assert_eq!(q.max_design_pressure_mpa(), Some(2.4));
        assert_eq!(recommended_pn_rating(2.4), "PN25");
        assert_eq!(recommended_class_rating(2.4), "Class 300");
        assert_eq!(q.next_tag("N"), "N3");
        assert_eq!(q.total_shell_length_mm(), 3200.0);
        assert_eq!(q.parent_choices(&["shell"]).len(), 1);
    }
}
