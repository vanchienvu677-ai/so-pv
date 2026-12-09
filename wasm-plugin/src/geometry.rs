//! 向后兼容门面：`geometry::*` 统一重导出 `core::cad_ops`、`core::pipeline` 与 `builders::{shell_head, nozzle}`。
//!
//! 现有 15 个业务模块通过 `crate::geometry::*` 调用，保持 100% API 零破坏兼容；
//! 新代码可直接引用 `crate::core::{cad_ops, pipeline}` 与 `crate::builders::{shell_head, nozzle}`。

pub use crate::builders::nozzle::insert_nozzle;
pub use crate::builders::shell_head::{
    insert_dished_head, insert_flat_head, insert_head, insert_shell, insert_spherical_head,
    sync_layout,
};
pub(crate) use crate::core::cad_ops::{
    create_component, cut_bolt_circle_pattern, main_insertion_point, rotate_vertical_bodies,
    try_with_rollback,
};
pub use crate::core::pipeline::{radial_dir, radial_dir_vertical};
