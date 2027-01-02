//! 通用箱式容器与环保水处理装备工程自检引擎。

use crate::model::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckSeverity {
    Ok,
    Warning,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckFinding {
    pub basin_tag: String,
    pub severity: CheckSeverity,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckReport {
    pub ok: bool,
    pub error_count: usize,
    pub warning_count: usize,
    pub findings: Vec<CheckFinding>,
}

pub fn check_basin(b: &BasinSpec) -> Vec<CheckFinding> {
    let mut out = Vec::new();

    // 1. 池深 ≥ 2.8m 时底板刚度警告
    if b.height_mm >= 2800.0 && b.bottom_thk_mm < 10.0 {
        out.push(CheckFinding {
            basin_tag: b.tag.clone(),
            severity: CheckSeverity::Warning,
            code: "BOTTOM_THK_LOW".into(),
            message: format!("槽高 {:.0} mm（静水压较大），底板 δ{:.0} 偏薄，建议 ≥ δ10。", b.height_mm, b.bottom_thk_mm),
        });
    }

    // 2. 隔板位置越界检查
    for pt in &b.partitions {
        let limit = if pt.normal_axis.eq_ignore_ascii_case("X") { b.length_mm } else { b.width_mm };
        if pt.position_mm <= 0.0 || pt.position_mm >= limit {
            out.push(CheckFinding {
                basin_tag: b.tag.clone(),
                severity: CheckSeverity::Error,
                code: "PARTITION_OUT_OF_RANGE".into(),
                message: format!("隔板 {} 位置 {:.0} mm 超出槽体范围 (0, {:.0})。", pt.id, pt.position_mm, limit),
            });
        }
    }

    // 3. 四棱台泥斗斜角检查
    for hp in b.hoppers() {
        let ang = hp.slope_angle_deg();
        if ang < 45.0 {
            out.push(CheckFinding {
                basin_tag: b.tag.clone(),
                severity: CheckSeverity::Warning,
                code: "HOPPER_SLOPE_LOW".into(),
                message: format!("泥斗 {} 斜壁倾角 {:.1}° < 45°，存在积泥堵塞风险。", hp.id, ang),
            });
        }
    }

    // 4. 刮泥机间隙检查
    for sc in &b.scrapers {
        if sc.kind == ScraperKind::CenterDrive && sc.hopper_clearance_mm < 20.0 {
            out.push(CheckFinding {
                basin_tag: b.tag.clone(),
                severity: CheckSeverity::Error,
                code: "SCRAPER_CLEARANCE_TIGHT".into(),
                message: format!("刮泥机 {} 运行间隙 {:.0} mm 过小（建议 35~60 mm）。", sc.id, sc.hopper_clearance_mm),
            });
        }
    }

    // 5. 格栅盖板与走道板投影重叠检查
    if let Some(acc) = &b.access {
        if let Some([wx0, wx1, wy0, wy1]) = acc.walkway_rect_mm {
            for it in &b.internals {
                if let WaterInternalSpec::FrpGrating { id, x_range_mm, y_range_mm, .. } = it {
                    let ox = (x_range_mm[1].min(wx1) - x_range_mm[0].max(wx0)).max(0.0);
                    let oy = (y_range_mm[1].min(wy1) - y_range_mm[0].max(wy0)).max(0.0);
                    if ox > 5.0 && oy > 5.0 {
                        out.push(CheckFinding {
                            basin_tag: b.tag.clone(),
                            severity: CheckSeverity::Warning,
                            code: "GRATING_WALKWAY_OVERLAP".into(),
                            message: format!("格栅盖板 {} 与走道板重叠 {:.2} m²，建议去重。", id, ox * oy / 1_000_000.0),
                        });
                    }
                }
            }
        }
    }

    // 6. 高架底架与槽底标高一致性检查
    if let SupportSpec::ElevatedSkid(sk) = &b.support {
        if (sk.height_mm - b.origin_mm[2]).abs() > 1.0 {
            out.push(CheckFinding {
                basin_tag: b.tag.clone(),
                severity: CheckSeverity::Warning,
                code: "SKID_HEIGHT_MISMATCH".into(),
                message: format!("高架底座高 {:.0} mm 与槽底标高 Z={:.0} mm 不一致。", sk.height_mm, b.origin_mm[2]),
            });
        }
    }

    out
}

pub fn check_project(doc: &EnvProjectDoc) -> CheckReport {
    let mut findings = Vec::new();
    for b in &doc.basins {
        findings.extend(check_basin(b));
    }
    let error_count = findings.iter().filter(|f| f.severity == CheckSeverity::Error).count();
    let warning_count = findings.iter().filter(|f| f.severity == CheckSeverity::Warning).count();
    CheckReport {
        ok: error_count == 0,
        error_count,
        warning_count,
        findings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::{list_presets, preset_by_id};

    #[test]
    fn all_presets_pass_zero_errors_and_warnings() {
        for info in list_presets() {
            let doc = preset_by_id(info.id, DetailLevel::Standard).unwrap();
            let rep = check_project(&doc);
            assert!(rep.ok, "样板 {} 有错误: {:?}", info.id, rep.findings);
            assert_eq!(rep.warning_count, 0, "样板 {} 有警告: {:?}", info.id, rep.findings);
        }
    }
}
