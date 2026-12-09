//! 主壳体建造器：筒节（`insert-shell`）、四类封头（椭圆/球形/平盖/碟形）与串联重排（`pv-sync`）。

mod curved_heads;
mod flat_dished;
mod shell;
mod sync;

pub use curved_heads::{insert_head, insert_spherical_head};
pub use flat_dished::{insert_dished_head, insert_flat_head};
pub use shell::insert_shell;
pub use sync::sync_layout;

/// 三次贝塞尔逼近四分之一圆的控制系数。
pub(super) const KAPPA: f64 = 0.552_284_749_830_793_4;

pub(super) fn sgn(v: f64, sign: f64) -> f64 {
    sign * v
}
