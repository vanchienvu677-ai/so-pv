//! 参数化 3D 建造器层（Phase 2~3 拆分自 `geometry.rs` / `accessory.rs` / `vertical_support.rs`）。
//!
//! - `shell_head`：筒节（`insert-shell`）、四类封头（椭圆/球形/平盖/碟形）与串联重排（`pv-sync`）；
//! - `nozzle`：管口与标准管法兰、密封面、RTJ 环槽、盲板与紧固件（`insert-nozzle`）；
//! - `accessory`：10 类通用标准附件（吊耳/铭牌/视镜/液位计/接地耳/安全阀/呼吸阀/阻火器/平台/钢直梯）；
//! - `vertical_support`：5 类立式支座（耳座/裙座/腿式/支承式/刚性环）。

pub mod accessory;
pub mod agitator;
pub mod coil;
pub mod cone;
pub mod internal;
pub mod lining;
pub mod manhole;
pub mod nozzle;
pub mod repad;
pub mod saddle;
pub mod shell_head;
pub mod stiffener;
pub mod tube_bundle;
pub mod vertical_support;
pub mod vessel_flange;
