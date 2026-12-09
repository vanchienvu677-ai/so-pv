//! 向后兼容门面：`catalog::*` 统一重导出 `crate::standards::*`。
//!
//! 现有 18 个业务模块通过 `crate::catalog::*` 调用标准查表，保持 100% API 零破坏兼容；
//! 新代码可直接引用 `crate::standards::{pipe_flange, manhole, vessel_flange, spec, ...}`。

pub use crate::standards::*;
