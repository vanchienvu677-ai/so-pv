//! 通用箱式容器、非标槽体与环保水处理装备共享核心库（无 WASM 依赖，支持原生单测）。

pub mod bom;
pub mod check;
pub mod model;
pub mod presets;

pub use bom::{
    compute_basin_bom, compute_project_bom, export_bom_csv, BasinBomReport, BomRow, BomSummary,
    ProjectBomReport,
};
pub use check::{check_basin, check_project, CheckFinding, CheckReport, CheckSeverity};
pub use model::*;
pub use presets::{
    list_presets, preset_aeration_filter_basin, preset_by_id, preset_inclined_plate_sed_basin,
    preset_multi_stage_react_tank, preset_neutralization_basin, preset_pickling_heating_tank,
    preset_react_and_sed_suite, PresetInfo,
};

/// Schema 版本号（用于 `storage@0.1` 持久化兼容校验）。
pub const SCHEMA_VERSION: u32 = 1;
