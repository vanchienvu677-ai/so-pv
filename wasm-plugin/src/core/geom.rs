//! 共享几何原语与安全草图辅助（消除各建造器间重复实现并统一防劣弧/防除零口径）。

use crate::craft::plugin::types::PluginError;
use crate::store::cmd;
use serde_json::json;

/// 圆柱/圆盘外缘指定切向偏距处的弦交半径（始终钳位在 `[0, radius]`，杜绝负数开方 `NaN`）。
#[inline]
pub fn arc_chord_r(radius: f64, half_width: f64) -> f64 {
    let r = radius.max(0.0);
    let w = half_width.max(0.0);
    if w >= r {
        return 0.0;
    }
    (r * r - w * w).max(0.0).sqrt()
}

/// 三维点积。
#[inline]
pub fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// 三维向量归一化（零向量兜底返回 `[1, 0, 0]`）。
#[inline]
pub fn normalize3(v: [f64; 3]) -> [f64; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if n > 1e-12 {
        [v[0] / n, v[1] / n, v[2] / n]
    } else {
        [1.0, 0.0, 0.0]
    }
}

/// 在 `XZ` 平面绘制由两段对称 `180°` 圆弧闭合的圆（供 `solid.revolve` 使用，兼容无 `sketch.circle` 闭合轮廓限制）。
pub fn sketch_circle_xz(sk_name: &str, cx: f64, r: f64) -> Result<(), PluginError> {
    cmd("sketch.create", json!({ "plane": "XZ", "name": sk_name }))?;
    // 拆成 3 段 120° 圆弧，彻底消除整 180° 单段圆弧因浮点微偏走劣弧的风险
    let pts: Vec<[f64; 2]> = [0.0_f64, 120.0, 240.0]
        .iter()
        .map(|deg| {
            let a = deg.to_radians();
            [cx + r * a.cos(), r * a.sin()]
        })
        .collect();
    for i in 0..3 {
        cmd(
            "sketch.arc.center_point",
            json!({
                "center": [cx, 0.0],
                "start": pts[i],
                "end": pts[(i + 1) % 3],
                "clockwise": false,
            }),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arc_chord_and_normalize_handle_boundaries() {
        assert!((arc_chord_r(500.0, 300.0) - 400.0).abs() < 1e-9);
        assert_eq!(arc_chord_r(100.0, 150.0), 0.0);
        assert_eq!(arc_chord_r(-10.0, 5.0), 0.0);
        assert_eq!(normalize3([0.0, 0.0, 0.0]), [1.0, 0.0, 0.0]);
        let u = normalize3([3.0, 4.0, 0.0]);
        assert!((dot3(u, u) - 1.0).abs() < 1e-12);
    }
}
