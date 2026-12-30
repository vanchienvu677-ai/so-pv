//! 统一几何坐标系抽象（`AnchorFrame`）与命令执行通道（快通道 vs 长任务通道）。
//!
//! 为后续立式容器原生 `+Z` 建模预留统一局部坐标系接口，同时保持卧式 `+X` 零回归。

use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;

/// 容器装配方位。
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VesselOrientation {
    /// 卧式：主轴 `+X`，`radial_dir(a) = [0, cos a, -sin a]`；
    /// 水平侧面 `0°=+Y`、`180°=-Y`，**罐顶为 `270° (+Z)`、罐底为 `90° (-Z)`**（与鞍座/向导/人孔一致）。
    Horizontal,
    /// 立式：主轴 `+Z`，沿 `-Z` 俯视 0° 为 `+Y`，顺时针（90° 为 `+X`）。
    Vertical,
}

#[allow(dead_code)]
impl VesselOrientation {
    pub fn from_str_lossy(s: &str) -> Self {
        if s.trim().eq_ignore_ascii_case("vertical") {
            Self::Vertical
        } else {
            Self::Horizontal
        }
    }

    pub fn axis_vec(self) -> [f64; 3] {
        match self {
            Self::Horizontal => [1.0, 0.0, 0.0],
            Self::Vertical => [0.0, 0.0, 1.0],
        }
    }

    pub fn radial_dir(self, angle_deg: f64) -> [f64; 3] {
        match self {
            Self::Horizontal => radial_dir(angle_deg),
            Self::Vertical => radial_dir_vertical(angle_deg),
        }
    }
}

/// 方位角 → 径向单位向量。卧式：`0°=+Y`、`90°=-Z`（罐底）、`180°=-Y`、`270°=+Z`（罐顶）。
/// 保持与 `saddle`/`wizard`/`manhole` 现有几何方位一致，避免破坏已保存模型。
pub fn radial_dir(angle_deg: f64) -> [f64; 3] {
    let a = angle_deg.to_radians();
    [0.0, a.cos(), -a.sin()]
}

/// 立式方位角 → 径向单位向量：沿 -Z 看（俯视），0° 为 +Y，顺时针 → 90° 落 +X。
/// 与 Schema `angle_convention.vertical`（view=-Z, zero=+Y, cw）一致。
pub fn radial_dir_vertical(angle_deg: f64) -> [f64; 3] {
    let a = angle_deg.to_radians();
    [a.sin(), a.cos(), 0.0]
}

/// 构件局部锚点坐标系：统一封装轴向、径向与切向投影，屏蔽卧式 `+X` 与立式 `+Z` 差异。
#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub struct AnchorFrame {
    pub origin: [f64; 3],
    pub axial: [f64; 3],
    pub radial: [f64; 3],
    pub tangent: [f64; 3],
}

#[allow(dead_code)]
impl AnchorFrame {
    /// 按设备方位、轴向位置与方位角构造标准筒体表面锚点坐标系。
    pub fn on_shell(
        orientation: VesselOrientation,
        axial_pos_mm: f64,
        radius_mm: f64,
        angle_deg: f64,
    ) -> Self {
        let axial = orientation.axis_vec();
        let radial = orientation.radial_dir(angle_deg);
        let tangent = [
            axial[1] * radial[2] - axial[2] * radial[1],
            axial[2] * radial[0] - axial[0] * radial[2],
            axial[0] * radial[1] - axial[1] * radial[0],
        ];
        let origin = [
            axial[0] * axial_pos_mm + radial[0] * radius_mm,
            axial[1] * axial_pos_mm + radial[1] * radius_mm,
            axial[2] * axial_pos_mm + radial[2] * radius_mm,
        ];
        Self {
            origin,
            axial,
            radial,
            tangent,
        }
    }

    /// 局部偏移 `(da, dr, dt)` → 世界坐标。
    pub fn point_at(&self, da: f64, dr: f64, dt: f64) -> [f64; 3] {
        [
            self.origin[0] + self.axial[0] * da + self.radial[0] * dr + self.tangent[0] * dt,
            self.origin[1] + self.axial[1] * da + self.radial[1] * dr + self.tangent[1] * dt,
            self.origin[2] + self.axial[2] * da + self.radial[2] * dr + self.tangent[2] * dt,
        ]
    }
}

/// 执行通道类型（对应 SolidCraft 普通命令 vs `"job": true` 长任务）。
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionChannel {
    /// 普通命令入口（256 host_calls，支持实时预览）。
    FastCommand,
    /// 长任务入口（`"job": true`，>=1,048,576 host_calls，自动跳过预览并支持取消）。
    LongJob,
}

/// 长任务循环中的协同取消检查点。
pub fn check_cancelled() -> Result<(), PluginError> {
    if control::cancelled() {
        return Err(PluginError::Cancelled);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchor_frame_horizontal_matches_legacy_x_axis() {
        let f0 = AnchorFrame::on_shell(VesselOrientation::Horizontal, 1200.0, 812.0, 0.0);
        assert_eq!(f0.origin, [1200.0, 812.0, 0.0]);
        assert_eq!(f0.axial, [1.0, 0.0, 0.0]);
        assert_eq!(f0.radial, [0.0, 1.0, 0.0]);
        assert_eq!(f0.point_at(0.0, 200.0, 0.0), [1200.0, 1012.0, 0.0]);
    }

    #[test]
    fn anchor_frame_vertical_uses_z_axis_and_clockwise_plan() {
        let f90 = AnchorFrame::on_shell(VesselOrientation::Vertical, 2500.0, 600.0, 90.0);
        assert!((f90.origin[0] - 600.0).abs() < 1e-9);
        assert!(f90.origin[1].abs() < 1e-9);
        assert!((f90.origin[2] - 2500.0).abs() < 1e-9);
        assert_eq!(f90.axial, [0.0, 0.0, 1.0]);
    }
}
