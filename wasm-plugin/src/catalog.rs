//! 材质与标准件牌的映射（骨架阶段只做材质，标准件库随后续增量接入）。

use crate::error::invalid;
use crate::craft::plugin::types::PluginError;

/// 图号牌号 → 宿主内置材质名。
/// 几何与 BOM 用牌号（如 Q345R），宿主赋材用内置名（Steel），两者不混。
pub fn host_material(grade: &str) -> Result<&'static str, PluginError> {
    let g = grade.trim().to_ascii_uppercase();
    let host = match g.as_str() {
        "Q235B" | "Q245R" | "Q345R" | "16MNR" | "20#" | "20G" => "Steel",
        "S30408" | "S31603" | "06CR19NI10" | "022CR17NI12MO2" => "Stainless Steel",
        "TA2" | "TA1" => "Titanium",
        "" => {
            return Err(invalid(
                "material",
                "材质不能为空；请选择 Q345R / Q235B / S30408 / TA2 等牌号",
            ))
        }
        other => {
            return Err(invalid(
                "material",
                format!("暂不支持材质 {other}；可先按钢/不锈钢/钛三类选择"),
            ))
        }
    };
    Ok(host)
}

/// 密度（kg/m³），用于后续重量汇总；仅收录骨架期需要的常用牌号。
pub fn density_kg_m3(grade: &str) -> Option<f64> {
    Some(match grade.trim().to_ascii_uppercase().as_str() {
        "Q235B" | "Q245R" | "Q345R" | "16MNR" => 7850.0,
        "S30408" | "S31603" => 7930.0,
        "TA2" | "TA1" => 4510.0,
        _ => return None,
    })
}
