//! 通用箱式容器与环保水处理装备三维建模器集合。

pub mod basin;
pub mod equipment;
pub mod frame;
pub mod internals;
pub mod nozzle_access;

use crate::cad::{activate_root, create_and_activate_component, delete_component_best_effort};
use crate::craft::plugin::types::PluginError;
use env_schema::{BasinSpec, DetailLevel};

/// 生成稳定的槽体组件名称（用于增量重建与删除精确同步）。
pub fn canonical_component_name(b: &BasinSpec) -> String {
    format!("{}_{}", b.tag, b.name)
}

/// 原子构建/重建单座箱式容器/水处理池及其全部支承、内件、动设备、接管与通行附件。
pub fn build_full_basin(b: &mut BasinSpec, detail: DetailLevel) -> Result<(), PluginError> {
    let comp_name = canonical_component_name(b);
    if let Some(old_name) = b.component_name.as_deref() {
        delete_component_best_effort(old_name)?;
    }
    // 防重：确保同名旧组件已清除
    delete_component_best_effort(&comp_name)?;
    b.component_name = Some(comp_name.clone());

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
    activate_root()?;
    Ok(())
}

/// 增量修改槽体参数后执行整槽原子重建。
pub fn rebuild_basin(b: &mut BasinSpec, detail: DetailLevel) -> Result<(), PluginError> {
    build_full_basin(b, detail)
}
