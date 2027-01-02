//! 通用箱式容器与环保水处理装备三维建模器集合。

pub mod basin;
pub mod equipment;
pub mod frame;
pub mod internals;
pub mod nozzle_access;

use crate::cad::create_and_activate_component;
use crate::craft::plugin::types::PluginError;
use env_schema::{BasinSpec, DetailLevel};

/// 一键完整构建单座箱式容器/水处理池及其全部支承、内件、动设备、接管与通行附件。
pub fn build_full_basin(b: &BasinSpec, detail: DetailLevel) -> Result<(), PluginError> {
    let comp_name = format!(
        "{}_{}_{:.0}x{:.0}x{:.0}",
        b.tag,
        b.name,
        b.length_mm,
        b.width_mm,
        b.origin_mm[2] + b.height_mm
    );
    create_and_activate_component(&comp_name)?;

    // 1. 支承结构（高架底座 / 矮支腿）
    frame::build_support(b, detail)?;
    // 2. 槽体外壳、隔板、顶盖、泥斗（含底板开方口与隐藏草图）
    basin::build_basin_shell(b)?;
    // 3. 外加劲肋与顶部圈梁
    frame::build_stiffener_grid(b)?;
    // 4. 防腐内衬层
    basin::build_lining(b)?;
    // 5. 7 类通用工艺内件（含 FRP 格栅自动穿轴开圆孔）
    internals::build_internals(b)?;
    // 6. 搅拌装置（跨梁/侧入）
    equipment::build_agitators(b)?;
    // 7. 刮泥/刮渣机（中心传动/行车式）
    equipment::build_scrapers(b)?;
    // 8. 6 面接管与真通孔切割（必须放在池壁/底板/底衬之后执行！）
    nozzle_access::build_nozzles(b, detail)?;
    // 9. 走道、避让桥架护栏踢脚板、贴壁护笼直梯
    nozzle_access::build_access(b)?;

    // 若泥斗存在，最后再次确保底板与底衬在泥斗内腔处已贯通
    basin::cut_hopper_openings_in_floor(b)?;
    Ok(())
}
