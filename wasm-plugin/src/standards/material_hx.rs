//! 材质、衬里与换热器工艺标准（GB/T 150 / GB/T 151 / HG/T 20538 / NB/T 47008）。

use crate::craft::plugin::types::PluginError;

pub use crate::standards::data::hx_data::{
    find_gb151_tie_rod, find_gb151_tube_pitch, find_gb151_tubesheet_hole_tolerance,
    gb151_baffle_min_thickness_mm,
};
pub use crate::standards::data::materials_data::{
    find_vent_hole_boss, is_crmo_steel, lining_flange_bolt_extra_mm, lining_spec, lookup_lining,
    lookup_material,
};
#[allow(unused_imports)]
pub use crate::standards::data::process_rules_data::{
    find_skirt_chair_dim, gb150_pwht_required, gb150_pwht_required_with_context,
    gb150_pwht_required_with_temp, gb150_pwht_rule, gb150_pwht_threshold_mm,
    recommend_gb985_groove, PwhtContext, PwhtRule,
};

/// 图号牌号 → 宿主内置材质名（全系金属、复合板与钢衬牌号统一走 `materials_data`）。
pub fn host_material(grade: &str) -> Result<&'static str, PluginError> {
    crate::standards::data::materials_data::host_material(grade)
}

/// 常用牌号理论密度（kg/m³，统一走 `materials_data`）。
pub fn density_kg_m3(grade: &str) -> f64 {
    crate::standards::data::materials_data::density_kg_m3(grade)
}

