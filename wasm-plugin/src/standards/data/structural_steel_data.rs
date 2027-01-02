//! 常用热轧型钢截面尺寸与理论米重标准表（已抽离至共享 Crate `pv-standards`）。

#[allow(unused_imports)]
pub use pv_standards::structural_steel_data::{
    find_structural_steel, list_structural_steel_by_category, StructuralSteelSpec,
    STRUCTURAL_STEEL_TABLE,
};
