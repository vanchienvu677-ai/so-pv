//! 工程交付清单兼容门面：实际实现已拆分至 `crate::reports::{format, bom, nozzle_table, drawing_sheet}`。

pub use crate::reports::{run_bom, run_drawing_sheet, run_nozzle_table};
