//! 国标/行标统一标准库（Phase 1 模块化拆分）。
//!
//! 按设备专业域划分为独立子模块，并通过 `spec` 模块提供 UI 与建造器共享的唯一真实数据源（SSOT）。

pub mod accessory;
pub mod data;
pub mod head_repad;
pub mod lookup;
pub mod manhole;
pub mod material_hx;
pub mod pipe_flange;
pub mod saddle;
pub mod spec;
pub mod vertical_support;
pub mod vessel_flange;

pub use accessory::*;
pub use head_repad::*;
pub use lookup::lookup;
pub use manhole::*;
pub use material_hx::*;
pub use pipe_flange::*;
pub use saddle::*;
pub use vertical_support::*;
pub use vessel_flange::*;
