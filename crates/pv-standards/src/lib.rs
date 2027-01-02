//! 湖阳工业共享国标/行标纯 Rust 数据库（无 WASM 依赖，供 `so-pv` 与 `so-env` 共用）。

pub mod flange_pn10_data;
pub mod structural_steel_data;

pub use flange_pn10_data::{
    find_pipe_spec, find_pn10_flange, material_density_kg_m3, PipeSpec, Pn10FlangeSpec,
};
pub use structural_steel_data::{
    find_structural_steel, list_structural_steel_by_category, StructuralSteelSpec,
    STRUCTURAL_STEEL_TABLE,
};
