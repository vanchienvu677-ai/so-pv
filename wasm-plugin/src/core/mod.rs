//! 压力容器插件核心基础设施层（Phase 2 解耦）。
//!
//! - `cad_ops`：宿主 CAD 建模原语、组件/参数资源回滚、螺栓孔阵列压缩与调用预算常量；
//! - `context`：单次调用统一运行时上下文（`RunContext`）；
//! - `pipeline`：卧式（`+X`）/立式（`+Z`）统一局部坐标系 `AnchorFrame`、执行通道与取消检查。

pub mod cad_ops;
pub mod context;
pub mod geom;
pub mod pipeline;
