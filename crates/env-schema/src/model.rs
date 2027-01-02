//! 面向环保水处理、湿法冶金、化工防腐、电镀酸洗全行业的通用箱式容器与非标槽体数据模型。
//!
//! 设计原则：零客户名硬编码、零手填重量/面积覆盖，所有工程量 100% 由几何参数与 `pv-standards` 物理实算。

use serde::{Deserialize, Serialize};

/// 湖阳报价核算口径分类枚举（与成本核算表 J 列 1:1 映射）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum QuoteBomCategory {
    /// 主体金属/塑料板材、型钢、接管法兰及 5% 焊接下料损耗
    Cs,
    /// 底部钢构底座或支腿框架
    Frame,
    /// 防腐内衬实衬面积（m²）
    Lining,
    /// 不锈钢内件（集水槽、支架、盘管、格栅等）
    Ss304,
    /// PP 斜板/斜管/塑料填料模块（m²）
    Pp,
    /// 顶部玻璃钢 FRP / 钢格栅盖板（去重净面积 m²）
    Frp,
    /// 成套搅拌装置
    Agit,
    /// 成套刮泥/刮渣机
    Scraper,
}

impl QuoteBomCategory {
    pub fn as_code(self) -> &'static str {
        match self {
            Self::Cs => "CS",
            Self::Frame => "FRAME",
            Self::Lining => "LINING",
            Self::Ss304 => "SS304",
            Self::Pp => "PP",
            Self::Frp => "FRP",
            Self::Agit => "AGIT",
            Self::Scraper => "SCRAPER",
        }
    }
}

/// 通用工程分部归类（独立于单一公司报价格式）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineeringGroup {
    Shell,
    Structure,
    Lining,
    Internals,
    Equipment,
    Piping,
    Access,
    Allowance,
}

impl EngineeringGroup {
    pub fn as_label(self) -> &'static str {
        match self {
            Self::Shell => "主体槽壳与隔板",
            Self::Structure => "加劲与支承钢构",
            Self::Lining => "内防腐衬里",
            Self::Internals => "工艺内件",
            Self::Equipment => "成套动设备",
            Self::Piping => "接管与法兰紧固件",
            Self::Access => "走道护栏与爬梯",
            Self::Allowance => "焊接与下料损耗",
        }
    }
}

/// 建模精细度分级。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DetailLevel {
    /// 默认推荐：省略 M20 锚栓与法兰双螺母逐颗建体，速度更快且控制宿主开销
    #[default]
    Standard,
    /// 出图/视觉验收级：完整生成柱脚锚栓与法兰螺柱双螺母细节
    Detailed,
}

/// 多槽工程顶层文档（支持任意多台设备并排联动与乐观锁）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvProjectDoc {
    pub schema_version: u32,
    pub data_revision: u64,
    pub project_name: String,
    #[serde(default)]
    pub detail_level: DetailLevel,
    #[serde(default)]
    pub basins: Vec<BasinSpec>,
}

impl Default for EnvProjectDoc {
    fn default() -> Self {
        Self {
            schema_version: crate::SCHEMA_VERSION,
            data_revision: 0,
            project_name: "新建非标箱槽工程".into(),
            detail_level: DetailLevel::Standard,
            basins: Vec::new(),
        }
    }
}

/// 槽体底型。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BottomStyle {
    /// 平底
    #[default]
    Flat,
    /// 排净斜底（沿 X 或 Y 方向单向微坡）
    Sloped { slope_deg: f64, axis: String },
    /// 四棱台/方锥泥斗阵列（任意数量、尺寸与坐标）
    HopperArray { hoppers: Vec<HopperSpec> },
}

/// 槽体顶型。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TopStyle {
    /// 全敞口
    #[default]
    Open,
    /// 分区盖板（由走道板与格栅内件组成）
    PartialCover,
    /// 螺栓可拆密闭平顶盖（适用于酸洗/废气收集/中和槽）
    RemovableFlatCover { flange_width_mm: f64, thk_mm: f64 },
}

/// 槽体支承方式。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SupportSpec {
    /// 平底直接落地基础
    #[default]
    GroundFlat,
    /// 高架钢结构底座（任意高度、型钢底梁、管柱阵列与交叉剪刀斜撑）
    ElevatedSkid(SkidFrameSpec),
    /// 型钢矮支腿框架（适用于酸洗槽/调配槽离地检修）
    LegFrame {
        height_mm: f64,
        leg_steel: String,
        leg_xs_mm: Vec<f64>,
        base_plate_mm: [f64; 3],
    },
    /// 埋地加强（外壁加密竖肋）
    BuriedReinforced { extra_rib_factor: f64 },
}

/// 隔板过水形式。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum PartitionFlowType {
    /// 全封闭满高隔墙
    #[default]
    FullWall,
    /// 下过水折流板（底部留缝）
    Underflow { bottom_gap_mm: f64 },
    /// 上溢流堰板（顶部留缝）
    OverflowWeir { top_gap_mm: f64 },
    /// 带过水方孔隔墙
    Ported { port_w_mm: f64, port_h_mm: f64 },
}

/// 通用内部分格/折流隔板规格（任意方向、起止范围与过水形式）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartitionSpec {
    pub id: String,
    /// 隔板法向：`"X"`（板面垂直 X 轴，即横隔板）或 `"Y"`（板面垂直 Y 轴，即纵隔板）
    pub normal_axis: String,
    /// 隔板沿法向轴位置（相对池体原点，mm）
    pub position_mm: f64,
    /// 沿正交水平轴的起止区间 `[start, end]`（mm，相对池体原点）
    pub span_mm: [f64; 2],
    pub thk_mm: f64,
    /// 隔板全高（None = 等于池高）
    #[serde(default)]
    pub height_mm: Option<f64>,
    #[serde(default)]
    pub flow_type: PartitionFlowType,
}

/// 防腐内衬类型（支持非金属/不锈钢自动免衬）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LiningKind {
    #[default]
    None,
    PreVulcButylRubber,
    HotVulcButylRubber,
    Pe,
    Po,
    Ptfe,
    GlassFlake,
    EpoxyPaint,
}

impl LiningKind {
    pub fn as_label(self) -> &'static str {
        match self {
            Self::None => "无内衬",
            Self::PreVulcButylRubber => "预硫化丁基橡胶",
            Self::HotVulcButylRubber => "热硫化丁基橡胶",
            Self::Pe => "PE 内衬",
            Self::Po => "PO 内衬",
            Self::Ptfe => "PTFE 内衬",
            Self::GlassFlake => "乙烯基玻璃鳞片",
            Self::EpoxyPaint => "环氧防腐漆",
        }
    }

    pub fn density_kg_m3(self) -> f64 {
        match self {
            Self::PreVulcButylRubber | Self::HotVulcButylRubber => 1250.0,
            Self::Pe => 950.0,
            Self::Po => 920.0,
            Self::Ptfe => 2200.0,
            Self::GlassFlake => 1450.0,
            Self::EpoxyPaint => 1350.0,
            Self::None => 0.0,
        }
    }
}

/// 单座通用矩形槽/箱式容器/水处理池完整参数模型。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BasinSpec {
    pub id: String,
    /// SolidCraft 画布中对应的组件名（向后兼容旧 JSON）
    #[serde(default)]
    pub component_name: Option<String>,
    /// 设备位号（如 `T-01`、`R-101`、`S-01`）
    pub tag: String,
    /// 设备中文名称
    pub name: String,
    /// 基准原点 `[X, Y, Z]`（mm，Z 为槽底外表面标高；落地 `Z=0`）
    pub origin_mm: [f64; 3],
    pub length_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub bottom_thk_mm: f64,
    pub wall_thk_mm: f64,
    /// 主体材质：`Q235B / Q345R / S30408 / S31603 / S22053 / PPH / PP / FRP`
    #[serde(default = "default_carbon_steel")]
    pub material: String,
    /// 底型
    #[serde(default)]
    pub bottom_style: BottomStyle,
    /// 顶型
    #[serde(default)]
    pub top_style: TopStyle,
    /// 支承型式
    #[serde(default)]
    pub support: SupportSpec,
    /// 任意横/纵/折流隔板列表
    #[serde(default)]
    pub partitions: Vec<PartitionSpec>,
    /// 外壁加劲肋与圈梁
    #[serde(default)]
    pub stiffener_grid: Option<StiffenerGridSpec>,
    /// 防腐内衬
    #[serde(default)]
    pub lining: Option<BoxLiningSpec>,
    /// 搅拌装置列表（顶插跨梁/侧入式）
    #[serde(default)]
    pub agitators: Vec<AgitatorSpec>,
    /// 刮泥/刮渣机列表（中心传动/行车式）
    #[serde(default)]
    pub scrapers: Vec<ScraperSpec>,
    /// 7 类通用工艺内件列表
    #[serde(default)]
    pub internals: Vec<WaterInternalSpec>,
    /// 6 面工艺接管列表
    #[serde(default)]
    pub nozzles: Vec<PlanarNozzleSpec>,
    /// 走道、护栏与爬梯附件
    #[serde(default)]
    pub access: Option<BasinAccessSpec>,
}

impl BasinSpec {
    /// 获取槽体包含的所有泥斗切片（平底/斜底返回空切片）。
    pub fn hoppers(&self) -> &[HopperSpec] {
        match &self.bottom_style {
            BottomStyle::HopperArray { hoppers } => hoppers.as_slice(),
            _ => &[],
        }
    }

    /// 判断主体材质是否为自身耐蚀材料（不锈钢/塑料/玻璃钢，通常免衬胶）。
    pub fn is_corrosion_resistant_shell(&self) -> bool {
        let m = self.material.trim().to_ascii_uppercase();
        m.contains("304")
            || m.contains("316")
            || m.contains("2205")
            || m == "PP"
            || m == "PPH"
            || m == "PE"
            || m == "FRP"
    }
}

fn default_carbon_steel() -> String {
    "Q235B".into()
}

/// 中空四棱台斜壁泥斗规格（全由几何公式派生斜高、倾角、斜面积与钢重）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HopperSpec {
    pub id: String,
    pub center_xy_mm: [f64; 2],
    pub top_size_mm: [f64; 2],
    pub bot_size_mm: [f64; 2],
    pub depth_mm: f64,
    /// 泥斗底口相对槽底外表面 Z 偏移（mm，向下为负）
    #[serde(default)]
    pub bot_z_offset_mm: f64,
    pub thk_mm: f64,
    #[serde(default = "default_carbon_steel")]
    pub material: String,
}

impl HopperSpec {
    pub fn slope_angle_deg(&self) -> f64 {
        let dx = (self.top_size_mm[0] - self.bot_size_mm[0]).max(0.0) * 0.5;
        let dy = (self.top_size_mm[1] - self.bot_size_mm[1]).max(0.0) * 0.5;
        let ax = self.depth_mm.atan2(dx.max(1e-6)).to_degrees();
        let ay = self.depth_mm.atan2(dy.max(1e-6)).to_degrees();
        ax.min(ay)
    }

    pub fn side_area_m2(&self) -> f64 {
        let (ax, ay) = (self.top_size_mm[0], self.top_size_mm[1]);
        let (bx, by) = (self.bot_size_mm[0], self.bot_size_mm[1]);
        let h = self.depth_mm;
        let slant_x = (h * h + ((ay - by) * 0.5).powi(2)).sqrt();
        let slant_y = (h * h + ((ax - bx) * 0.5).powi(2)).sqrt();
        ((ax + bx) * slant_x + (ay + by) * slant_y) / 1_000_000.0
    }

    pub fn inner_opening_at_z_offset(&self, z_offset_mm: f64) -> [f64; 2] {
        let t = ((z_offset_mm - self.bot_z_offset_mm) / self.depth_mm.max(1.0)).clamp(0.0, 1.0);
        let wx = self.bot_size_mm[0] + (self.top_size_mm[0] - self.bot_size_mm[0]) * t - 2.0 * self.thk_mm;
        let wy = self.bot_size_mm[1] + (self.top_size_mm[1] - self.bot_size_mm[1]) * t - 2.0 * self.thk_mm;
        [wx.max(0.0), wy.max(0.0)]
    }
}

/// 外壁加劲肋与顶部圈梁规格。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StiffenerGridSpec {
    pub vertical_steel: String,
    pub vertical_spacing_mm: f64,
    pub horizontal_steel: String,
    pub horizontal_elevations_mm: Vec<f64>,
    pub rim_steel: String,
}

/// 底部高架钢结构底座规格（重量 100% 按 `pv-standards` 实长实算）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkidFrameSpec {
    pub height_mm: f64,
    pub beam_steel: String,
    pub column_od_mm: f64,
    pub column_thk_mm: f64,
    pub column_xs_mm: Vec<f64>,
    pub brace_steel: String,
    pub base_plate_mm: [f64; 3],
}

/// 池体防腐内衬规格（面积 100% 由池体+隔板双面+泥斗斜壁+翻边实算）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoxLiningSpec {
    pub kind: LiningKind,
    pub thickness_mm: f64,
    #[serde(default = "default_flange_wrap")]
    pub top_wrap_mm: f64,
    /// 内衬最高液位/上沿覆盖高度（None = 全高）
    #[serde(default)]
    pub coverage_height_mm: Option<f64>,
}

fn default_flange_wrap() -> f64 {
    50.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AgitatorMount {
    #[default]
    TopBeam,
    SideEntry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ImpellerKind {
    #[default]
    PitchedBlade,
    Turbine,
    Propeller,
    Anchor,
}

/// 通用搅拌装置规格（支持顶插跨梁与侧入式、4 种桨型、任意多台坐标）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgitatorSpec {
    pub id: String,
    #[serde(default)]
    pub mount: AgitatorMount,
    #[serde(default)]
    pub impeller: ImpellerKind,
    /// 安装中心 `[X, Y]`（顶插）或 `[X/Y, Z]`（侧入）
    pub center_xy_mm: [f64; 2],
    /// 顶插跨梁方向 `"X"` / `"Y"`
    pub beam_axis: String,
    pub beam_span_mm: [f64; 2],
    pub beam_steel: String,
    pub motor_kw: f64,
    pub shaft_od_mm: f64,
    pub bottom_clearance_mm: f64,
    pub impeller_od_mm: f64,
    pub impeller_stages: u32,
    /// 侧入式安装壁面（仅 `SideEntry` 使用：`"-X"/"X"/"-Y"/"Y"` 与标高 `z_mm`）
    #[serde(default)]
    pub side_face: Option<String>,
    #[serde(default)]
    pub side_z_mm: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ScraperKind {
    /// 中心传动刮泥机（配四棱台泥斗）
    #[default]
    CenterDrive,
    /// 行车式刮泥刮渣机（配平流沉淀池/调节池）
    BridgeTraveling,
}

/// 通用刮泥/刮渣机规格。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScraperSpec {
    pub id: String,
    #[serde(default)]
    pub kind: ScraperKind,
    pub center_xy_mm: [f64; 2],
    pub bridge_width_mm: f64,
    pub bridge_steel: String,
    pub shaft_od_mm: f64,
    pub baffle_cyl_od_mm: f64,
    pub baffle_cyl_z_mm: [f64; 2],
    #[serde(default = "default_scraper_gap")]
    pub hopper_clearance_mm: f64,
    /// 关联泥斗 ID（中心传动型自动贴合泥斗倾角）
    #[serde(default)]
    pub hopper_id: Option<String>,
    /// 行车行程区间（仅 `BridgeTraveling` 使用）
    #[serde(default)]
    pub travel_x_range_mm: Option<[f64; 2]>,
}

fn default_scraper_gap() -> f64 {
    45.0
}

/// 7 类通用环保与化工箱槽内件。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WaterInternalSpec {
    /// 1. 斜板/斜管沉淀模块（自动避让稳流筒）
    InclinedPlate {
        id: String,
        x_range_mm: [f64; 2],
        y_range_mm: [f64; 2],
        z_bottom_mm: f64,
        plate_height_mm: f64,
        angle_deg: f64,
        pitch_mm: f64,
        avoid_center_xy_mm: Option<[f64; 2]>,
        avoid_radius_mm: f64,
        #[serde(default = "default_pp")]
        material: String,
    },
    /// 2. U 型三角形锯齿/平口溢流集水槽
    WeirTrough {
        id: String,
        x_range_mm: [f64; 2],
        y_centers_mm: Vec<f64>,
        width_mm: f64,
        depth_mm: f64,
        z_top_mm: f64,
        notch_pitch_mm: f64,
        #[serde(default = "default_ss304")]
        material: String,
        #[serde(default = "default_trough_thk")]
        wall_thk_mm: f64,
    },
    /// 3. FRP / 钢格栅盖板（自动避让走道/桥架并按穿轴坐标开圆孔）
    FrpGrating {
        id: String,
        x_range_mm: [f64; 2],
        y_range_mm: [f64; 2],
        thickness_mm: f64,
        #[serde(default)]
        shaft_holes: Vec<[f64; 3]>,
        #[serde(default = "default_one_u32")]
        panels: u32,
        #[serde(default = "default_frp")]
        material: String,
    },
    /// 4. 穿孔布水管 / 曝气管阵（主管 + 等距支管阵列）
    PerforatedPipe {
        id: String,
        x_range_mm: [f64; 2],
        y_range_mm: [f64; 2],
        z_mm: f64,
        header_dn: u32,
        branch_dn: u32,
        branch_count: u32,
        #[serde(default = "default_ss304")]
        material: String,
    },
    /// 5. 填料 / 滤料支撑格栅（BAF 滤池、生物接触氧化池、酸洗支撑架）
    PackingGrid {
        id: String,
        x_range_mm: [f64; 2],
        y_range_mm: [f64; 2],
        z_mm: f64,
        bar_height_mm: f64,
        bar_pitch_mm: f64,
        #[serde(default = "default_ss304")]
        material: String,
    },
    /// 6. 槽内蛇形加热 / 冷却盘管（酸洗槽、电镀槽、结晶槽）
    HeatingCoil {
        id: String,
        x_range_mm: [f64; 2],
        y_mm: f64,
        z_range_mm: [f64; 2],
        pipe_od_mm: f64,
        pipe_thk_mm: f64,
        passes: u32,
        #[serde(default = "default_ss316")]
        material: String,
    },
    /// 7. 独立折流/挡渣/稳流板
    Baffle {
        id: String,
        x_mm: f64,
        y_range_mm: [f64; 2],
        z_range_mm: [f64; 2],
        thickness_mm: f64,
        #[serde(default = "default_carbon_steel")]
        material: String,
    },
}

fn default_pp() -> String { "PP".into() }
fn default_frp() -> String { "FRP".into() }
fn default_ss304() -> String { "S30408".into() }
fn default_ss316() -> String { "S31603".into() }
fn default_trough_thk() -> f64 { 3.0 }
fn default_one_u32() -> u32 { 1 }

/// 6 面工艺/排气/排泥接管规格（支持任意 DN 与自动真通孔）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanarNozzleSpec {
    pub id: String,
    pub tag: String,
    /// 宿主面：`"+X"` / `"-X"` / `"+Y"` / `"-Y"` / `"-Z"` / `"+Z"`
    pub face: String,
    /// 接管中心 `[X, Y, Z]`（相对池体原点，位于宿主外表面）
    pub center_mm: [f64; 3],
    pub dn: u32,
    pub projection_mm: f64,
    #[serde(default = "default_true")]
    pub cut_opening: bool,
    #[serde(default = "default_true")]
    pub lined_flange: bool,
    #[serde(default)]
    pub pn_bar: Option<u32>,
}

fn default_true() -> bool { true }

/// 池边自动避让障碍区间（工作桥、门洞、跨梁）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockedInterval {
    pub start_mm: f64,
    pub end_mm: f64,
    /// 若落在桥面范围内，填入相对池底的桥面顶标高，立柱自动抬齐至此标高
    pub bridge_top_z_offset_mm: Option<f64>,
    #[serde(default = "default_true")]
    pub break_toeboard: bool,
}

/// 池顶走道板、安全黄护栏与直梯/护笼直梯规格。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BasinAccessSpec {
    #[serde(default)]
    pub walkway_rect_mm: Option<[f64; 4]>,
    #[serde(default)]
    pub guardrail_edges: Vec<String>,
    #[serde(default = "default_guardrail_h")]
    pub guardrail_height_mm: f64,
    #[serde(default)]
    pub ladder_edge: Option<String>,
    #[serde(default)]
    pub ladder_offset_mm: f64,
    /// 高于 2.0 m 时默认带护笼，也可强制指定
    #[serde(default = "default_true")]
    pub with_cage: bool,
    #[serde(default)]
    pub extra_blocked_y_minus: Vec<BlockedInterval>,
    #[serde(default)]
    pub extra_blocked_y_plus: Vec<BlockedInterval>,
}

fn default_guardrail_h() -> f64 { 1050.0 }
