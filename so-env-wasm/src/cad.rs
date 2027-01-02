//! 通用三维 CAD 原语与右手定则空间算子（固化全部 SolidCraft 实测避坑经验）。

use crate::craft::plugin::types::PluginError;
use crate::store::cmd;
use serde_json::json;

/// 统一配色预设（十六进制 RGB）。
pub struct Palette;
impl Palette {
    pub const SHELL_CS: &'static str = "#2F5B7C";
    pub const SHELL_SS: &'static str = "#A8B4BF";
    pub const SHELL_PP: &'static str = "#D4E4EE";
    pub const STEEL_DARK: &'static str = "#263544";
    pub const STEEL_GRAY: &'static str = "#52606D";
    pub const LINING_RUBBER: &'static str = "#1F2429";
    pub const MOTOR_BLUE: &'static str = "#1D5E96";
    pub const SAFETY_YELLOW: &'static str = "#F5B700";
    pub const FRP_GREEN: &'static str = "#2EAD77";
    pub const PP_BLUE: &'static str = "#2EA3D4";
    pub const SS304: &'static str = "#B5C0C9";
    pub const SCRAPER_ORANGE: &'static str = "#C87317";
    pub const ALARM_RED: &'static str = "#D93829";
    pub const GASKET_BLACK: &'static str = "#1A1A1A";
}

/// 激活顶层根组件（新建顶层组件前必须调用）。
pub fn activate_root() -> Result<(), PluginError> {
    let _ = cmd("component.activate", json!({ "component": 0 }))?;
    Ok(())
}

/// 在根组件下新建中文命名组件并激活。
pub fn create_and_activate_component(name: &str) -> Result<(), PluginError> {
    activate_root()?;
    let _ = cmd(
        "component.create",
        json!({ "name": name, "activate": true }),
    )?;
    Ok(())
}

/// 按名称删除旧组件（预检 `component.list`，不存在或已被用户手动删除则跳过）。
pub fn delete_component_best_effort(name: &str) -> Result<(), PluginError> {
    if name.trim().is_empty() {
        return Ok(());
    }
    activate_root()?;
    if let Ok(list) = cmd(
        "component.list",
        json!({ "compact": true, "bodies": false }),
    ) {
        if let Some(comps) = list.get("components").and_then(serde_json::Value::as_array) {
            let exists = comps.iter().any(|c| {
                c.get("name").and_then(serde_json::Value::as_str) == Some(name)
                    || c.as_str() == Some(name)
            });
            if !exists {
                return Ok(());
            }
        }
    }
    match cmd("component.delete", json!({ "component": name })) {
        Ok(_) => Ok(()),
        Err(err) => {
            let msg = format!("{err:?}").to_ascii_lowercase();
            if msg.contains("no component") || msg.contains("not found") {
                Ok(())
            } else {
                Err(err)
            }
        }
    }
}

/// 赋不透明 PBR 外观（忽略轻微错误，保证几何构建不因上色失败回滚）。
pub fn paint_opaque(bodies: &[&str], color: &str, metallic: f64, roughness: f64) {
    if bodies.is_empty() {
        return;
    }
    let _ = cmd(
        "appearance.assign",
        json!({
            "bodies": bodies,
            "color": color,
            "opacity": 1.0,
            "pbr": { "metallic": metallic, "roughness": roughness, "dielectric_ior": 1.5 }
        }),
    );
}

/// 赋半透明外观（**严禁传 `pbr`**，避免宿主报错 `opaque PBR requires numeric opacity 1`）。
pub fn paint_translucent(bodies: &[&str], color: &str, opacity: f64) {
    if bodies.is_empty() {
        return;
    }
    let _ = cmd(
        "appearance.assign",
        json!({
            "bodies": bodies,
            "color": color,
            "opacity": opacity.clamp(0.05, 0.95)
        }),
    );
}

/// 创建实心长方体（按角点 `corner` 与尺寸 `[lx, ly, lz]`）。
pub fn box_corner(
    name: &str,
    corner: [f64; 3],
    length: f64,
    width: f64,
    height: f64,
) -> Result<(), PluginError> {
    let _ = cmd(
        "solid.box",
        json!({
            "corner": corner,
            "length": length.max(0.5),
            "width": width.max(0.5),
            "height": height.max(0.5),
            "operation": "new_body",
            "body_name": name
        }),
    )?;
    Ok(())
}

/// 创建实心长方体（按中心点 `center` 与尺寸 `[lx, ly, lz]`）。
pub fn box_center(
    name: &str,
    center: [f64; 3],
    length: f64,
    width: f64,
    height: f64,
) -> Result<(), PluginError> {
    let _ = cmd(
        "solid.box",
        json!({
            "center": center,
            "length": length.max(0.5),
            "width": width.max(0.5),
            "height": height.max(0.5),
            "operation": "new_body",
            "body_name": name
        }),
    )?;
    Ok(())
}

/// 创建圆柱体（轴向 `"X"` / `"Y"` / `"Z"`）。
pub fn cylinder(
    name: &str,
    base: [f64; 3],
    axis: &str,
    diameter: f64,
    height: f64,
) -> Result<(), PluginError> {
    let _ = cmd(
        "solid.cylinder",
        json!({
            "base": base,
            "axis": axis,
            "diameter": diameter.max(0.5),
            "height": height.max(0.5),
            "operation": "new_body",
            "body_name": name
        }),
    )?;
    Ok(())
}

/// 创建空心圆管（外圆柱减去内圆柱，一次成闭实体）。
pub fn hollow_tube(
    name: &str,
    base: [f64; 3],
    axis: &str,
    od: f64,
    id: f64,
    height: f64,
) -> Result<(), PluginError> {
    cylinder(name, base, axis, od, height)?;
    let offset_b = match axis {
        "X" => [base[0] - 2.0, base[1], base[2]],
        "Y" => [base[0], base[1] - 2.0, base[2]],
        _ => [base[0], base[1], base[2] - 2.0],
    };
    let _ = cmd(
        "solid.cylinder",
        json!({
            "base": offset_b,
            "axis": axis,
            "diameter": id.max(0.5),
            "height": height + 4.0,
            "operation": "cut",
            "participants": [name]
        }),
    )?;
    Ok(())
}

/// 对指定宿主体执行圆孔布尔切割（用于接管/FRP 穿轴真通孔）。
pub fn cut_cylinder(
    base: [f64; 3],
    axis: &str,
    diameter: f64,
    height: f64,
    participants: &[&str],
) -> Result<(), PluginError> {
    if participants.is_empty() {
        return Ok(());
    }
    let _ = cmd(
        "solid.cylinder",
        json!({
            "base": base,
            "axis": axis,
            "diameter": diameter.max(0.5),
            "height": height.max(0.5),
            "operation": "cut",
            "participants": participants
        }),
    )?;
    Ok(())
}

/// 对指定宿主体执行方口布尔切割（用于泥斗底板贯通/踢脚板断开）。
pub fn cut_box_center(
    center: [f64; 3],
    length: f64,
    width: f64,
    height: f64,
    participants: &[&str],
) -> Result<(), PluginError> {
    if participants.is_empty() {
        return Ok(());
    }
    let _ = cmd(
        "solid.box",
        json!({
            "center": center,
            "length": length.max(0.5),
            "width": width.max(0.5),
            "height": height.max(0.5),
            "operation": "cut",
            "participants": participants
        }),
    )?;
    Ok(())
}

/// 右手定则精确斜撑/斜刮臂（支持 XZ 平面与 YZ 平面任意两点连线，零悬空误差）。
///
/// - XZ 平面：绕 `+Y` 旋转 `-atan2(dz, dx)`；
/// - YZ 平面：绕 `+X` 旋转 `+atan2(dz, dy)`。
pub fn oriented_strut(
    name: &str,
    p1: [f64; 3],
    p2: [f64; 3],
    thickness: f64,
    width: f64,
) -> Result<(), PluginError> {
    let dx = p2[0] - p1[0];
    let dy = p2[1] - p1[1];
    let dz = p2[2] - p1[2];
    let mid = [
        (p1[0] + p2[0]) * 0.5,
        (p1[1] + p2[1]) * 0.5,
        (p1[2] + p2[2]) * 0.5,
    ];
    let len = (dx * dx + dy * dy + dz * dz).sqrt().max(1.0);
    if dx.abs() >= dy.abs() {
        // 主方向在 XZ 平面
        box_center(name, mid, len, thickness, width)?;
        let angle_deg = -dz.atan2(dx).to_degrees();
        if angle_deg.abs() > 0.05 {
            let _ = cmd(
                "solid.move",
                json!({
                    "bodies": [name],
                    "origin": mid,
                    "axis": [0.0, 1.0, 0.0],
                    "angle": format!("{angle_deg:.4} deg")
                }),
            )?;
        }
    } else {
        // 主方向在 YZ 平面
        box_center(name, mid, thickness, len, width)?;
        let angle_deg = dz.atan2(dy).to_degrees();
        if angle_deg.abs() > 0.05 {
            let _ = cmd(
                "solid.move",
                json!({
                    "bodies": [name],
                    "origin": mid,
                    "axis": [1.0, 0.0, 0.0],
                    "angle": format!("{angle_deg:.4} deg")
                }),
            )?;
        }
    }
    Ok(())
}

/// 隐藏指定名称的辅助草图（如泥斗 `loft` 截面草图），保持模型视图干净。
pub fn hide_sketches(names: &[String]) {
    if names.is_empty() {
        return;
    }
    let _ = cmd(
        "browser.visibility",
        json!({ "items": names, "visible": false }),
    );
}

/// 旋转矩形板（用于 60° PP 斜板或 45° 折叶搅拌桨）。
pub fn rotated_plate(
    name: &str,
    center: [f64; 3],
    dims: [f64; 3],
    axis: [f64; 3],
    angle_deg: f64,
) -> Result<(), PluginError> {
    box_center(name, center, dims[0], dims[1], dims[2])?;
    if angle_deg.abs() > 0.05 {
        let _ = cmd(
            "solid.move",
            json!({
                "bodies": [name],
                "origin": center,
                "axis": axis,
                "angle": format!("{angle_deg:.4} deg")
            }),
        )?;
    }
    Ok(())
}

/// 建一个槽钢截面（腹板+双翼缘并集为单一名称实体，或 3 件简洁钢构）。
/// 为保证极致稳健与零布尔失败，统一采用 3 件紧凑命名（`w`/`f1`/`f2`）。
#[allow(clippy::too_many_arguments)]
pub fn channel_beam(
    prefix: &str,
    p_start: [f64; 3],
    length: f64,
    axis: &str,
    h: f64,
    b: f64,
    tw: f64,
    tf: f64,
    color: &str,
) -> Result<Vec<String>, PluginError> {
    let nw = format!("{prefix}_腹");
    let nf1 = format!("{prefix}_上翼");
    let nf2 = format!("{prefix}_下翼");
    match axis {
        "X" => {
            box_corner(&nw, p_start, length, tw, h)?;
            box_corner(&nf1, [p_start[0], p_start[1], p_start[2] + h - tf], length, b, tf)?;
            box_corner(&nf2, p_start, length, b, tf)?;
        }
        "Y" => {
            box_corner(&nw, p_start, tw, length, h)?;
            box_corner(&nf1, [p_start[0], p_start[1], p_start[2] + h - tf], b, length, tf)?;
            box_corner(&nf2, p_start, b, length, tf)?;
        }
        _ => {
            // 竖向 Z
            box_corner(&nw, p_start, tw, h, length)?;
            box_corner(&nf1, p_start, b, tf, length)?;
            box_corner(&nf2, [p_start[0], p_start[1] + h - tf, p_start[2]], b, tf, length)?;
        }
    }
    paint_opaque(&[&nw, &nf1, &nf2], color, 0.72, 0.42);
    Ok(vec![nw, nf1, nf2])
}

/// 建一个工字钢/H型钢梁（腹板 + 上下翼缘，沿 X 或 Y 方向）。
#[allow(clippy::too_many_arguments)]
pub fn ibeam_span(
    prefix: &str,
    center_xy_zbot: [f64; 3],
    length: f64,
    axis: &str,
    h: f64,
    b: f64,
    tw: f64,
    tf: f64,
    color: &str,
) -> Result<Vec<String>, PluginError> {
    let [cx, cy, zb] = center_xy_zbot;
    let nw = format!("{prefix}_腹");
    let nf1 = format!("{prefix}_上翼");
    let nf2 = format!("{prefix}_下翼");
    if axis == "X" {
        box_corner(&nw, [cx - length * 0.5, cy - tw * 0.5, zb], length, tw, h)?;
        box_corner(&nf1, [cx - length * 0.5, cy - b * 0.5, zb + h - tf], length, b, tf)?;
        box_corner(&nf2, [cx - length * 0.5, cy - b * 0.5, zb], length, b, tf)?;
    } else {
        box_corner(&nw, [cx - tw * 0.5, cy - length * 0.5, zb], tw, length, h)?;
        box_corner(&nf1, [cx - b * 0.5, cy - length * 0.5, zb + h - tf], b, length, tf)?;
        box_corner(&nf2, [cx - b * 0.5, cy - length * 0.5, zb], b, length, tf)?;
    }
    paint_opaque(&[&nw, &nf1, &nf2], color, 0.70, 0.45);
    Ok(vec![nw, nf1, nf2])
}

/// 根据主体材质返回推荐配色。
pub fn shell_color_for_material(material: &str) -> &'static str {
    let m = material.trim().to_ascii_uppercase();
    if m.contains("304") || m.contains("316") || m.contains("2205") {
        Palette::SHELL_SS
    } else if m == "PP" || m == "PPH" || m == "PE" {
        Palette::SHELL_PP
    } else if m == "FRP" {
        Palette::FRP_GREEN
    } else {
        Palette::SHELL_CS
    }
}
