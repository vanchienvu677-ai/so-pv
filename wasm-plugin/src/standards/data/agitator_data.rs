//! 搅拌器与传动装置数据表。
//!
//! 数据来源与限制（SOLI-3 P1-3）：
//! - GB/T 28575-2020 `YE3` / JB/T 12628-2016 + GB/T 3836-2021 `YBX3` 立式 B5 电机：型号/功率/转速/质量按标准样本；
//!   外形 `outer_diam_mm`/`body_length_mm` 为估算值（未录入 B5 接口 M/N/n×S/T/E/LB 原表），待核。
//! - `BLD` 立式摆线针轮减速机源自 HG/T 3140-1978（JB/T 2982-2016 为摆线针轮减速机 X 系列，非 BLD 原表）；
//!   SEW R/K 系列为厂家样本；两者的尺寸/功率/质量均为估算，待按原表/样本核对。
//! - HG/T 21566-1995（DJ 单支点）/ HG/T 21567-1995（SJ 双支点）原表按 A/B 型与公称直径分档（轴径 30~160 mm）；
//!   当前按轴径的 DJ-30~140/SJ-30~140 及 base_od/top_od/height/mass 为估算，未按 A/B 型原表重建，待核。
//! - HG/T 2098-2011 釜用机械密封：型式依据标准，高度/外径系数/质量为估算；
//!   填料箱无现行产品标准（HG/T 21537-1992 已废止，HG/T 20569-2013 为设计标准），尺寸/质量为估算。
//! - 联轴器按 HG/T 21570-1995 D 型夹壳联轴器（HG/T 21569.1-1995 为带短节联轴器）；尺寸/质量为估算。
//! - 桨叶型式引 HG/T 3796.1~12-2005 搅拌器桨叶产品标准，安装比例参考 HG/T 20569-2013（设计标准，非尺寸原表）。
//! - 底盖/机封/联轴器尺寸与质量在 `select_agitator_drive` 中为公式估算。
//! - HG/T 21564-1995 凸缘法兰原表（表 3.2-1/3.2-2）尚未实现，底盖/凸缘尺寸未按该原表录入。

/// GB/T 28575 / GB/T 3836 B5 立式法兰安装电机规格（4 极，同步 1500 rpm，额定 ~1440~1480 rpm）。
#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub struct MotorSpec {
    pub frame: &'static str,
    pub power_kw: f64,
    pub rpm: f64,
    pub outer_diam_mm: f64,
    pub body_length_mm: f64,
    pub flange_od_mm: f64,
    pub shaft_diam_mm: f64,
    pub mass_ye3_kg: f64,
    pub mass_ybx3_kg: f64,
}

pub const MOTORS_B5_4P: &[MotorSpec] = &[
    MotorSpec { frame: "80M2-4",  power_kw: 0.75, rpm: 1400.0, outer_diam_mm: 165.0, body_length_mm: 245.0, flange_od_mm: 200.0, shaft_diam_mm: 19.0, mass_ye3_kg: 18.0,  mass_ybx3_kg: 26.0  },
    MotorSpec { frame: "90S-4",   power_kw: 1.1,  rpm: 1410.0, outer_diam_mm: 185.0, body_length_mm: 270.0, flange_od_mm: 200.0, shaft_diam_mm: 24.0, mass_ye3_kg: 24.0,  mass_ybx3_kg: 34.0  },
    MotorSpec { frame: "90L-4",   power_kw: 1.5,  rpm: 1420.0, outer_diam_mm: 185.0, body_length_mm: 295.0, flange_od_mm: 200.0, shaft_diam_mm: 24.0, mass_ye3_kg: 28.0,  mass_ybx3_kg: 39.0  },
    MotorSpec { frame: "100L1-4", power_kw: 2.2,  rpm: 1430.0, outer_diam_mm: 210.0, body_length_mm: 325.0, flange_od_mm: 250.0, shaft_diam_mm: 28.0, mass_ye3_kg: 38.0,  mass_ybx3_kg: 52.0  },
    MotorSpec { frame: "100L2-4", power_kw: 3.0,  rpm: 1435.0, outer_diam_mm: 210.0, body_length_mm: 350.0, flange_od_mm: 250.0, shaft_diam_mm: 28.0, mass_ye3_kg: 44.0,  mass_ybx3_kg: 60.0  },
    MotorSpec { frame: "112M-4",  power_kw: 4.0,  rpm: 1440.0, outer_diam_mm: 235.0, body_length_mm: 365.0, flange_od_mm: 250.0, shaft_diam_mm: 28.0, mass_ye3_kg: 54.0,  mass_ybx3_kg: 72.0  },
    MotorSpec { frame: "132S-4",  power_kw: 5.5,  rpm: 1445.0, outer_diam_mm: 275.0, body_length_mm: 410.0, flange_od_mm: 300.0, shaft_diam_mm: 38.0, mass_ye3_kg: 78.0,  mass_ybx3_kg: 102.0 },
    MotorSpec { frame: "132M-4",  power_kw: 7.5,  rpm: 1450.0, outer_diam_mm: 275.0, body_length_mm: 450.0, flange_od_mm: 300.0, shaft_diam_mm: 38.0, mass_ye3_kg: 92.0,  mass_ybx3_kg: 118.0 },
    MotorSpec { frame: "160M-4",  power_kw: 11.0, rpm: 1460.0, outer_diam_mm: 330.0, body_length_mm: 515.0, flange_od_mm: 350.0, shaft_diam_mm: 42.0, mass_ye3_kg: 138.0, mass_ybx3_kg: 175.0 },
    MotorSpec { frame: "160L-4",  power_kw: 15.0, rpm: 1465.0, outer_diam_mm: 330.0, body_length_mm: 560.0, flange_od_mm: 350.0, shaft_diam_mm: 42.0, mass_ye3_kg: 162.0, mass_ybx3_kg: 205.0 },
    MotorSpec { frame: "180M-4",  power_kw: 18.5, rpm: 1470.0, outer_diam_mm: 375.0, body_length_mm: 590.0, flange_od_mm: 350.0, shaft_diam_mm: 48.0, mass_ye3_kg: 215.0, mass_ybx3_kg: 265.0 },
    MotorSpec { frame: "180L-4",  power_kw: 22.0, rpm: 1470.0, outer_diam_mm: 375.0, body_length_mm: 630.0, flange_od_mm: 350.0, shaft_diam_mm: 48.0, mass_ye3_kg: 240.0, mass_ybx3_kg: 295.0 },
    MotorSpec { frame: "200L-4",  power_kw: 30.0, rpm: 1475.0, outer_diam_mm: 420.0, body_length_mm: 680.0, flange_od_mm: 400.0, shaft_diam_mm: 55.0, mass_ye3_kg: 315.0, mass_ybx3_kg: 380.0 },
    MotorSpec { frame: "225S-4",  power_kw: 37.0, rpm: 1480.0, outer_diam_mm: 465.0, body_length_mm: 720.0, flange_od_mm: 450.0, shaft_diam_mm: 60.0, mass_ye3_kg: 385.0, mass_ybx3_kg: 465.0 },
    MotorSpec { frame: "225M-4",  power_kw: 45.0, rpm: 1480.0, outer_diam_mm: 465.0, body_length_mm: 755.0, flange_od_mm: 450.0, shaft_diam_mm: 60.0, mass_ye3_kg: 430.0, mass_ybx3_kg: 520.0 },
    MotorSpec { frame: "250M-4",  power_kw: 55.0, rpm: 1480.0, outer_diam_mm: 520.0, body_length_mm: 810.0, flange_od_mm: 550.0, shaft_diam_mm: 65.0, mass_ye3_kg: 540.0, mass_ybx3_kg: 650.0 },
    MotorSpec { frame: "280S-4",  power_kw: 75.0, rpm: 1485.0, outer_diam_mm: 580.0, body_length_mm: 875.0, flange_od_mm: 550.0, shaft_diam_mm: 75.0, mass_ye3_kg: 690.0, mass_ybx3_kg: 820.0 },
    MotorSpec { frame: "280M-4",  power_kw: 90.0, rpm: 1485.0, outer_diam_mm: 580.0, body_length_mm: 925.0, flange_od_mm: 550.0, shaft_diam_mm: 75.0, mass_ye3_kg: 780.0, mass_ybx3_kg: 930.0 },
];

/// 减速机规格（BLD 摆线针轮 / R 同轴斜齿轮 / K 伞齿轮直角减速机）。
#[derive(Debug, Clone, Copy)]
pub struct ReducerSpec {
    pub series: &'static str,
    pub model: &'static str,
    pub standard: &'static str,
    pub max_power_kw: f64,
    pub outer_diam_mm: f64,
    pub height_mm: f64,
    pub flange_od_mm: f64,
    pub mass_kg: f64,
}

pub const REDUCERS_BLD: &[ReducerSpec] = &[
    ReducerSpec { series: "BLD", model: "BLD1-17",  standard: "HG/T 3140-1978（BLD，尺寸/质量为估算）", max_power_kw: 1.5,  outer_diam_mm: 240.0, height_mm: 215.0, flange_od_mm: 260.0, mass_kg: 42.0  },
    ReducerSpec { series: "BLD", model: "BLD2-23",  standard: "HG/T 3140-1978（BLD，尺寸/质量为估算）", max_power_kw: 4.0,  outer_diam_mm: 285.0, height_mm: 245.0, flange_od_mm: 300.0, mass_kg: 68.0  },
    ReducerSpec { series: "BLD", model: "BLD3-23",  standard: "HG/T 3140-1978（BLD，尺寸/质量为估算）", max_power_kw: 7.5,  outer_diam_mm: 340.0, height_mm: 280.0, flange_od_mm: 350.0, mass_kg: 112.0 },
    ReducerSpec { series: "BLD", model: "BLD4-23",  standard: "HG/T 3140-1978（BLD，尺寸/质量为估算）", max_power_kw: 15.0, outer_diam_mm: 400.0, height_mm: 320.0, flange_od_mm: 420.0, mass_kg: 178.0 },
    ReducerSpec { series: "BLD", model: "BLD5-23",  standard: "HG/T 3140-1978（BLD，尺寸/质量为估算）", max_power_kw: 22.0, outer_diam_mm: 470.0, height_mm: 365.0, flange_od_mm: 480.0, mass_kg: 265.0 },
    ReducerSpec { series: "BLD", model: "BLD6-23",  standard: "HG/T 3140-1978（BLD，尺寸/质量为估算）", max_power_kw: 37.0, outer_diam_mm: 540.0, height_mm: 415.0, flange_od_mm: 560.0, mass_kg: 390.0 },
    ReducerSpec { series: "BLD", model: "BLD7-23",  standard: "HG/T 3140-1978（BLD，尺寸/质量为估算）", max_power_kw: 55.0, outer_diam_mm: 620.0, height_mm: 470.0, flange_od_mm: 640.0, mass_kg: 540.0 },
    ReducerSpec { series: "BLD", model: "BLD8-23",  standard: "HG/T 3140-1978（BLD，尺寸/质量为估算）", max_power_kw: 90.0, outer_diam_mm: 710.0, height_mm: 530.0, flange_od_mm: 740.0, mass_kg: 760.0 },
];

pub const REDUCERS_R: &[ReducerSpec] = &[
    ReducerSpec { series: "R", model: "RF57",  standard: "SEW R/K 系列厂家样本（尺寸/质量为估算）", max_power_kw: 2.2,  outer_diam_mm: 230.0, height_mm: 270.0, flange_od_mm: 250.0, mass_kg: 48.0  },
    ReducerSpec { series: "R", model: "RF77",  standard: "SEW R/K 系列厂家样本（尺寸/质量为估算）", max_power_kw: 5.5,  outer_diam_mm: 280.0, height_mm: 325.0, flange_od_mm: 300.0, mass_kg: 82.0  },
    ReducerSpec { series: "R", model: "RF87",  standard: "SEW R/K 系列厂家样本（尺寸/质量为估算）", max_power_kw: 11.0, outer_diam_mm: 335.0, height_mm: 380.0, flange_od_mm: 350.0, mass_kg: 138.0 },
    ReducerSpec { series: "R", model: "RF97",  standard: "SEW R/K 系列厂家样本（尺寸/质量为估算）", max_power_kw: 18.5, outer_diam_mm: 395.0, height_mm: 440.0, flange_od_mm: 400.0, mass_kg: 215.0 },
    ReducerSpec { series: "R", model: "RF107", standard: "SEW R/K 系列厂家样本（尺寸/质量为估算）", max_power_kw: 30.0, outer_diam_mm: 455.0, height_mm: 500.0, flange_od_mm: 450.0, mass_kg: 320.0 },
    ReducerSpec { series: "R", model: "RF137", standard: "SEW R/K 系列厂家样本（尺寸/质量为估算）", max_power_kw: 55.0, outer_diam_mm: 540.0, height_mm: 585.0, flange_od_mm: 550.0, mass_kg: 520.0 },
    ReducerSpec { series: "R", model: "RF147", standard: "SEW R/K 系列厂家样本（尺寸/质量为估算）", max_power_kw: 90.0, outer_diam_mm: 630.0, height_mm: 660.0, flange_od_mm: 660.0, mass_kg: 790.0 },
];

pub const REDUCERS_K: &[ReducerSpec] = &[
    ReducerSpec { series: "K", model: "KF67",  standard: "SEW R/K 系列厂家样本（尺寸/质量为估算）", max_power_kw: 4.0,  outer_diam_mm: 265.0, height_mm: 280.0, flange_od_mm: 250.0, mass_kg: 74.0  },
    ReducerSpec { series: "K", model: "KF87",  standard: "SEW R/K 系列厂家样本（尺寸/质量为估算）", max_power_kw: 11.0, outer_diam_mm: 340.0, height_mm: 350.0, flange_od_mm: 350.0, mass_kg: 155.0 },
    ReducerSpec { series: "K", model: "KF97",  standard: "SEW R/K 系列厂家样本（尺寸/质量为估算）", max_power_kw: 22.0, outer_diam_mm: 410.0, height_mm: 415.0, flange_od_mm: 450.0, mass_kg: 265.0 },
    ReducerSpec { series: "K", model: "KF107", standard: "SEW R/K 系列厂家样本（尺寸/质量为估算）", max_power_kw: 37.0, outer_diam_mm: 490.0, height_mm: 485.0, flange_od_mm: 450.0, mass_kg: 410.0 },
    ReducerSpec { series: "K", model: "KF127", standard: "SEW R/K 系列厂家样本（尺寸/质量为估算）", max_power_kw: 55.0, outer_diam_mm: 575.0, height_mm: 555.0, flange_od_mm: 550.0, mass_kg: 620.0 },
    ReducerSpec { series: "K", model: "KF157", standard: "SEW R/K 系列厂家样本（尺寸/质量为估算）", max_power_kw: 90.0, outer_diam_mm: 675.0, height_mm: 640.0, flange_od_mm: 660.0, mass_kg: 920.0 },
];

/// HG/T 21566-1995（DJ 单支点）/ HG/T 21567-1995（SJ 双支点）搅拌机架规格及 HG/T 21565-1995 安装底盖公称直径。
/// 注意：型号与尺寸为按轴径的估算值，尚未按 21566/21567 原表 A/B 型（公称直径分档）重建。
#[derive(Debug, Clone, Copy)]
pub struct FrameSpec {
    pub shaft_d_mm: f64,
    pub model_dj: &'static str,
    pub model_sj: &'static str,
    pub base_od_mm: f64,
    pub top_od_mm: f64,
    pub height_dj_mm: f64,
    pub height_sj_mm: f64,
    pub mass_dj_kg: f64,
    pub mass_sj_kg: f64,
    pub mounting_dn_mm: f64,
}

pub const FRAMES_HGT21566_21567: &[FrameSpec] = &[
    FrameSpec { shaft_d_mm: 30.0,  model_dj: "DJ-30",  model_sj: "SJ-30",  base_od_mm: 240.0, top_od_mm: 220.0, height_dj_mm: 220.0, height_sj_mm: 300.0, mass_dj_kg: 26.0,  mass_sj_kg: 42.0,  mounting_dn_mm: 200.0 },
    FrameSpec { shaft_d_mm: 40.0,  model_dj: "DJ-40",  model_sj: "SJ-40",  base_od_mm: 280.0, top_od_mm: 260.0, height_dj_mm: 255.0, height_sj_mm: 345.0, mass_dj_kg: 38.0,  mass_sj_kg: 60.0,  mounting_dn_mm: 250.0 },
    FrameSpec { shaft_d_mm: 50.0,  model_dj: "DJ-50",  model_sj: "SJ-50",  base_od_mm: 330.0, top_od_mm: 300.0, height_dj_mm: 290.0, height_sj_mm: 390.0, mass_dj_kg: 54.0,  mass_sj_kg: 84.0,  mounting_dn_mm: 300.0 },
    FrameSpec { shaft_d_mm: 60.0,  model_dj: "DJ-60",  model_sj: "SJ-60",  base_od_mm: 380.0, top_od_mm: 340.0, height_dj_mm: 330.0, height_sj_mm: 440.0, mass_dj_kg: 76.0,  mass_sj_kg: 118.0, mounting_dn_mm: 350.0 },
    FrameSpec { shaft_d_mm: 70.0,  model_dj: "DJ-70",  model_sj: "SJ-70",  base_od_mm: 430.0, top_od_mm: 380.0, height_dj_mm: 370.0, height_sj_mm: 495.0, mass_dj_kg: 105.0, mass_sj_kg: 160.0, mounting_dn_mm: 400.0 },
    FrameSpec { shaft_d_mm: 80.0,  model_dj: "DJ-80",  model_sj: "SJ-80",  base_od_mm: 480.0, top_od_mm: 430.0, height_dj_mm: 410.0, height_sj_mm: 550.0, mass_dj_kg: 142.0, mass_sj_kg: 215.0, mounting_dn_mm: 450.0 },
    FrameSpec { shaft_d_mm: 90.0,  model_dj: "DJ-90",  model_sj: "SJ-90",  base_od_mm: 530.0, top_od_mm: 470.0, height_dj_mm: 450.0, height_sj_mm: 600.0, mass_dj_kg: 185.0, mass_sj_kg: 280.0, mounting_dn_mm: 500.0 },
    FrameSpec { shaft_d_mm: 100.0, model_dj: "DJ-100", model_sj: "SJ-100", base_od_mm: 580.0, top_od_mm: 520.0, height_dj_mm: 490.0, height_sj_mm: 650.0, mass_dj_kg: 235.0, mass_sj_kg: 355.0, mounting_dn_mm: 500.0 },
    FrameSpec { shaft_d_mm: 110.0, model_dj: "DJ-110", model_sj: "SJ-110", base_od_mm: 630.0, top_od_mm: 560.0, height_dj_mm: 530.0, height_sj_mm: 700.0, mass_dj_kg: 295.0, mass_sj_kg: 440.0, mounting_dn_mm: 600.0 },
    FrameSpec { shaft_d_mm: 120.0, model_dj: "DJ-120", model_sj: "SJ-120", base_od_mm: 680.0, top_od_mm: 610.0, height_dj_mm: 575.0, height_sj_mm: 760.0, mass_dj_kg: 365.0, mass_sj_kg: 545.0, mounting_dn_mm: 600.0 },
    FrameSpec { shaft_d_mm: 130.0, model_dj: "DJ-130", model_sj: "SJ-130", base_od_mm: 730.0, top_od_mm: 650.0, height_dj_mm: 620.0, height_sj_mm: 815.0, mass_dj_kg: 445.0, mass_sj_kg: 660.0, mounting_dn_mm: 700.0 },
    FrameSpec { shaft_d_mm: 140.0, model_dj: "DJ-140", model_sj: "SJ-140", base_od_mm: 780.0, top_od_mm: 700.0, height_dj_mm: 665.0, height_sj_mm: 870.0, mass_dj_kg: 535.0, mass_sj_kg: 790.0, mounting_dn_mm: 700.0 },
];

/// HG/T 2098-2011 釜用机械密封与 HG/T 20569-2013 填料箱轴封型式及尺寸比例。
/// 高度/外径系数/质量为估算值，待按产品样本核对。
#[derive(Debug, Clone, Copy)]
pub struct SealSpec {
    pub code: &'static str,
    pub label_cn: &'static str,
    pub standard: &'static str,
    pub height_mm: f64,
    pub od_factor: f64,
    pub base_mass_kg: f64,
}

pub const SEALS_AGITATOR: &[SealSpec] = &[
    SealSpec { code: "single_mech", label_cn: "单端面机械密封（204/205型）", standard: "HG/T 2098-2011", height_mm: 135.0, od_factor: 2.35, base_mass_kg: 18.0 },
    SealSpec { code: "double_mech", label_cn: "双端面平衡型机械密封（206/207型）", standard: "HG/T 2098-2011", height_mm: 195.0, od_factor: 2.65, base_mass_kg: 34.0 },
    SealSpec { code: "packing",     label_cn: "釜用填料箱密封", standard: "HG/T 20569-2013 设计标准（尺寸/质量为估算；原 HG/T 21537-1992 已废止，无直接替代）", height_mm: 155.0, od_factor: 2.25, base_mass_kg: 22.0 },
];

/// 搅拌桨叶型式与几何比例（型式引 HG/T 3796.1~12-2005 桨叶产品标准；比例参考 HG/T 20569-2013 设计标准，非尺寸原表）。
#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub struct ImpellerSpec {
    pub code: &'static str,
    pub label_cn: &'static str,
    pub standard: &'static str,
    pub default_diam_ratio: f64,
    pub blade_count: u32,
    pub blade_height_ratio: f64,
    pub blade_thickness_mm: f64,
}

pub const IMPELLERS_HGT20569: &[ImpellerSpec] = &[
    ImpellerSpec { code: "paddle",    label_cn: "平直叶/折叶桨式搅拌器", standard: "HG/T 3796.1~12-2005 / HG/T 20569-2013", default_diam_ratio: 0.50, blade_count: 2, blade_height_ratio: 0.16, blade_thickness_mm: 12.0 },
    ImpellerSpec { code: "propeller", label_cn: "三叶推进式搅拌器",     standard: "HG/T 3796.1~12-2005 / HG/T 20569-2013", default_diam_ratio: 0.35, blade_count: 3, blade_height_ratio: 0.22, blade_thickness_mm: 10.0 },
    ImpellerSpec { code: "turbine",   label_cn: "六直叶圆盘涡轮搅拌器", standard: "HG/T 3796.1~12-2005 / HG/T 20569-2013", default_diam_ratio: 0.38, blade_count: 6, blade_height_ratio: 0.20, blade_thickness_mm: 10.0 },
    ImpellerSpec { code: "frame",     label_cn: "框式搅拌器",           standard: "HG/T 3796.1~12-2005 / HG/T 20569-2013", default_diam_ratio: 0.85, blade_count: 2, blade_height_ratio: 0.72, blade_thickness_mm: 14.0 },
    ImpellerSpec { code: "anchor",    label_cn: "锚式搅拌器",           standard: "HG/T 3796.1~12-2005 / HG/T 20569-2013", default_diam_ratio: 0.90, blade_count: 2, blade_height_ratio: 0.65, blade_thickness_mm: 14.0 },
];

/// 搅拌器整套选型与分项质量核算结果。
#[derive(Debug, Clone)]
pub struct AgitatorSelection {
    pub motor_series: String,
    pub motor_standard: &'static str,
    pub motor_model: String,
    pub motor: MotorSpec,
    pub motor_mass_kg: f64,

    pub reducer: ReducerSpec,
    pub frame_type: String,
    pub frame_standard: &'static str,
    pub frame_model: String,
    pub frame: FrameSpec,
    pub frame_height_mm: f64,
    pub frame_mass_kg: f64,

    pub seal: SealSpec,
    pub seal_od_mm: f64,
    pub seal_mass_kg: f64,
    pub base_flange_od_mm: f64,
    pub base_flange_thk_mm: f64,
    pub base_flange_mass_kg: f64,

    pub coupling_model: String,
    pub coupling_od_mm: f64,
    pub coupling_height_mm: f64,
    pub coupling_mass_kg: f64,

    pub shaft_diam_mm: f64,
    pub shaft_length_mm: f64,
    pub impeller: ImpellerSpec,
    pub impeller_diam_mm: f64,
    pub impeller_stages: u32,
    pub shaft_impeller_mass_kg: f64,

    pub total_mass_kg: f64,
}

pub fn lookup_motor(power_kw: f64) -> MotorSpec {
    MOTORS_B5_4P
        .iter()
        .copied()
        .find(|m| m.power_kw + 1e-6 >= power_kw)
        .unwrap_or(*MOTORS_B5_4P.last().unwrap())
}

pub fn lookup_reducer(series: &str, power_kw: f64) -> ReducerSpec {
    let table = match series.trim().to_ascii_uppercase().as_str() {
        "R" | "RF" => REDUCERS_R,
        "K" | "KF" => REDUCERS_K,
        _ => REDUCERS_BLD,
    };
    table
        .iter()
        .copied()
        .find(|r| r.max_power_kw + 1e-6 >= power_kw)
        .unwrap_or(*table.last().unwrap())
}

pub fn lookup_frame(shaft_d_mm: f64) -> FrameSpec {
    FRAMES_HGT21566_21567
        .iter()
        .copied()
        .find(|f| f.shaft_d_mm + 1e-6 >= shaft_d_mm)
        .unwrap_or(*FRAMES_HGT21566_21567.last().unwrap())
}

pub fn lookup_seal(seal_type: &str) -> SealSpec {
    SEALS_AGITATOR
        .iter()
        .copied()
        .find(|s| s.code.eq_ignore_ascii_case(seal_type.trim()))
        .unwrap_or(SEALS_AGITATOR[0])
}

pub fn lookup_impeller(impeller_type: &str) -> ImpellerSpec {
    IMPELLERS_HGT20569
        .iter()
        .copied()
        .find(|i| i.code.eq_ignore_ascii_case(impeller_type.trim()))
        .unwrap_or(IMPELLERS_HGT20569[0])
}

/// 按电机功率与目标转速估算标准搅拌轴径（HG/T 20569 经验扭转刚度初算，向上圆整至 HG/T 21567 轴径序列）。
pub fn recommended_shaft_diam_mm(power_kw: f64, speed_rpm: f64) -> f64 {
    let rpm = speed_rpm.max(10.0);
    let torque_nm = 9550.0 * power_kw / rpm;
    // 化工搅拌轴按许用切应力 [τ] ≈ 28 MPa 叠加悬臂弯矩安全系数 1.35：d >= 1.35 * (16*T/(π*τ))^(1/3)
    let d_calc = 1.35 * ((16.0 * torque_nm * 1000.0) / (std::f64::consts::PI * 28.0)).cbrt();
    lookup_frame(d_calc.max(30.0)).shaft_d_mm
}

/// 综合选型计算：电机 + 减速机 + 机架 + 轴封/底盖 + 联轴器 + 轴与桨叶。
#[allow(clippy::too_many_arguments)]
pub fn select_agitator_drive(
    motor_series: &str,
    power_kw: f64,
    reducer_series: &str,
    speed_rpm: f64,
    frame_type: &str,
    seal_type: &str,
    impeller_type: &str,
    impeller_stages: u32,
    vessel_di_mm: f64,
    shaft_diam_override_mm: Option<f64>,
    shaft_length_mm: f64,
    impeller_diam_override_mm: Option<f64>,
    rho_wetted_kg_m3: f64,
) -> AgitatorSelection {
    let ms = if motor_series.trim().eq_ignore_ascii_case("YBX3") {
        "YBX3"
    } else {
        "YE3"
    };
    let motor_std = if ms == "YBX3" {
        "JB/T 12628-2016 / GB/T 3836-2021"
    } else {
        "GB/T 28575-2020"
    };
    let motor = lookup_motor(power_kw);
    let motor_mass = if ms == "YBX3" {
        motor.mass_ybx3_kg
    } else {
        motor.mass_ye3_kg
    };
    let motor_model = format!("{ms}-{}", motor.frame);

    let reducer = lookup_reducer(reducer_series, motor.power_kw);

    let raw_shaft_d = shaft_diam_override_mm
        .filter(|&d| d >= 25.0)
        .unwrap_or_else(|| recommended_shaft_diam_mm(motor.power_kw, speed_rpm));
    let frame = lookup_frame(raw_shaft_d);
    let shaft_d = shaft_diam_override_mm.unwrap_or(frame.shaft_d_mm);

    let ftype = if frame_type.trim().eq_ignore_ascii_case("SJ") {
        "SJ"
    } else {
        "DJ"
    };
    let (frame_std, frame_model, frame_h, frame_m) = if ftype == "SJ" {
        ("HG/T 21567-1995", frame.model_sj.to_string(), frame.height_sj_mm, frame.mass_sj_kg)
    } else {
        ("HG/T 21566-1995", frame.model_dj.to_string(), frame.height_dj_mm, frame.mass_dj_kg)
    };

    let seal = lookup_seal(seal_type);
    let seal_od = (shaft_d * seal.od_factor).clamp(110.0, frame.base_od_mm * 0.72);
    let seal_mass = seal.base_mass_kg * (shaft_d / 50.0).powf(1.35);

    // HG/T 21565-1995 机械密封安装底盖法兰（略大于机架底座并对接设备顶口法兰）
    let base_flange_od = (frame.base_od_mm + 80.0).max(frame.mounting_dn_mm + 115.0);
    let base_flange_thk = (24.0 + shaft_d * 0.15).clamp(26.0, 48.0);
    let base_vol_m3 = std::f64::consts::PI
        * 0.25
        * (base_flange_od * base_flange_od - (shaft_d + 20.0).powi(2))
        * base_flange_thk
        * 1e-9;
    let base_flange_mass = (base_vol_m3 * 7850.0).max(12.0);

    // HG/T 21570-1995 D 型夹壳联轴器（HG/T 21569.1-1995 为带短节联轴器）；尺寸/质量为公式估算
    let coupling_od = (shaft_d * 2.4).clamp(90.0, 320.0);
    let coupling_h = (shaft_d * 1.9).clamp(80.0, 240.0);
    let coupling_mass = (0.0022 * shaft_d * shaft_d).clamp(4.5, 65.0);
    let coupling_model = format!("D-d{:.0}", shaft_d);

    let imp = lookup_impeller(impeller_type);
    let imp_diam = impeller_diam_override_mm
        .filter(|&d| d > 50.0)
        .unwrap_or_else(|| (vessel_di_mm * imp.default_diam_ratio).clamp(180.0, vessel_di_mm - 80.0));
    let stages = impeller_stages.clamp(1, 4);

    // 搅拌轴 + 桨叶接液部质量核算
    let shaft_vol_m3 = std::f64::consts::PI * 0.25 * shaft_d * shaft_d * shaft_length_mm * 1e-9;
    let blade_h = (imp_diam * imp.blade_height_ratio).clamp(40.0, 450.0);
    let blade_len = (imp_diam * 0.45).max(80.0);
    let one_stage_vol_m3 = match imp.code {
        "frame" | "anchor" => {
            // 框式/锚式按外框条带 + 横梁估算
            let strip_w = (imp_diam * 0.08).clamp(40.0, 120.0);
            let perimeter = imp_diam + 2.0 * blade_h + imp_diam * 0.7;
            perimeter * strip_w * imp.blade_thickness_mm * 1e-9
        }
        "turbine" => {
            let disc_vol = std::f64::consts::PI * 0.25 * (imp_diam * 0.65).powi(2) * imp.blade_thickness_mm * 1e-9;
            let blades_vol = (imp.blade_count as f64) * (imp_diam * 0.25) * blade_h * imp.blade_thickness_mm * 1e-9;
            disc_vol + blades_vol
        }
        _ => (imp.blade_count as f64) * blade_len * blade_h * imp.blade_thickness_mm * 1e-9,
    };
    let hub_vol_m3 = std::f64::consts::PI * 0.25 * (shaft_d * 1.9).powi(2) * (shaft_d * 1.6) * 1e-9;
    let wetted_mass = (shaft_vol_m3 + (stages as f64) * (one_stage_vol_m3 + hub_vol_m3)) * rho_wetted_kg_m3;

    let total_mass = motor_mass + reducer.mass_kg + frame_m + seal_mass + base_flange_mass + coupling_mass + wetted_mass;

    AgitatorSelection {
        motor_series: ms.to_string(),
        motor_standard: motor_std,
        motor_model,
        motor,
        motor_mass_kg: (motor_mass * 10.0).round() / 10.0,
        reducer,
        frame_type: ftype.to_string(),
        frame_standard: frame_std,
        frame_model,
        frame,
        frame_height_mm: frame_h,
        frame_mass_kg: (frame_m * 10.0).round() / 10.0,
        seal,
        seal_od_mm: seal_od.round(),
        seal_mass_kg: (seal_mass * 10.0).round() / 10.0,
        base_flange_od_mm: base_flange_od.round(),
        base_flange_thk_mm: base_flange_thk.round(),
        base_flange_mass_kg: (base_flange_mass * 10.0).round() / 10.0,
        coupling_model,
        coupling_od_mm: coupling_od.round(),
        coupling_height_mm: coupling_h.round(),
        coupling_mass_kg: (coupling_mass * 10.0).round() / 10.0,
        shaft_diam_mm: shaft_d,
        shaft_length_mm,
        impeller: imp,
        impeller_diam_mm: imp_diam.round(),
        impeller_stages: stages,
        shaft_impeller_mass_kg: (wetted_mass * 10.0).round() / 10.0,
        total_mass_kg: (total_mass * 10.0).round() / 10.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motor_and_reducer_lookup_selects_next_standard_tier() {
        let m = lookup_motor(7.5);
        assert_eq!(m.frame, "132M-4");
        assert_eq!(m.power_kw, 7.5);
        assert!(m.mass_ybx3_kg > m.mass_ye3_kg);

        let r_bld = lookup_reducer("BLD", 7.5);
        assert_eq!(r_bld.model, "BLD3-23");
        let r_hel = lookup_reducer("R", 11.0);
        assert_eq!(r_hel.model, "RF87");
        let r_bev = lookup_reducer("K", 18.5);
        assert_eq!(r_bev.model, "KF97");
    }

    #[test]
    fn select_agitator_drive_computes_consistent_mass_and_standards() {
        let sel = select_agitator_drive(
            "YBX3",
            11.0,
            "R",
            85.0,
            "SJ",
            "double_mech",
            "turbine",
            2,
            2000.0,
            None,
            2600.0,
            None,
            7930.0,
        );
        assert_eq!(sel.motor_standard, "JB/T 12628-2016 / GB/T 3836-2021");
        assert_eq!(sel.motor_model, "YBX3-160M-4");
        assert_eq!(sel.reducer.model, "RF87");
        assert_eq!(sel.frame_type, "SJ");
        assert_eq!(sel.frame_standard, "HG/T 21567-1995");
        assert_eq!(sel.seal.standard, "HG/T 2098-2011");
        assert!(sel.shaft_diam_mm >= 50.0);
        assert!((sel.impeller_diam_mm - 760.0).abs() <= 5.0);
        let sum = sel.motor_mass_kg
            + sel.reducer.mass_kg
            + sel.frame_mass_kg
            + sel.seal_mass_kg
            + sel.base_flange_mass_kg
            + sel.coupling_mass_kg
            + sel.shaft_impeller_mass_kg;
        assert!((sel.total_mass_kg - sum).abs() < 1.0);
    }
}
