//! 解析包络法干涉与焊缝净距筛查（`pv-check-interference`）。
//!
//! 设计约束（与规划 v1.6 §5.4 一致）：
//! - 纯只读（`effect: "read"`），不修改模型或存储；
//! - 所有环/纵焊缝坐标均由 `welds[]` 与 `topology::layout` 动态派生，不依赖硬编码坐标；
//! - 扫描：管口-管口（含补强圈/法兰包络）、管口-纵/环焊缝净距、管口-鞍座（含耐磨板外扩包角）、
//!   保温层埋没法兰/螺栓拆装净空、人孔开启净空；
//! - 默认焊缝净距阈值 `max(3·δn, 100 mm)` 可配置，报告明确标注为「工程筛查提示」，
//!   不作为 GB/T 150-2024 / TSG 21-2016 强制条款符合性判定。

use crate::catalog;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::schema::{Attachment, Document, MainComponent};
use crate::store;
use crate::topology::{self, Slot};
use serde::Serialize;
use serde_json::Value;
use std::f64::consts::PI;

pub const DISCLAIMER: &str = "本报告为解析包络法工程筛查提示（默认焊缝净距阈值 max(3δn, 100 mm) 可配置），不构成 GB/T 150-2024 或 TSG 21-2016 强制条款符合性判定。";

#[derive(Debug, Clone)]
pub struct CheckOptions {
    pub min_nozzle_clearance_mm: f64,
    pub min_weld_clearance_mm: Option<f64>,
    pub min_saddle_clearance_mm: f64,
    pub insulation_thickness_mm: Option<f64>,
}

impl Default for CheckOptions {
    fn default() -> Self {
        Self {
            min_nozzle_clearance_mm: 50.0,
            min_weld_clearance_mm: None,
            min_saddle_clearance_mm: 50.0,
            insulation_thickness_mm: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct InterferenceIssue {
    pub severity: &'static str, // "error" | "warning"
    pub kind: &'static str,
    pub items: Vec<String>,
    pub actual_mm: f64,
    pub threshold_mm: f64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CheckReport {
    pub ok: bool,
    pub disclaimer: &'static str,
    pub error_count: usize,
    pub warning_count: usize,
    pub checked_nozzles: usize,
    pub checked_welds: usize,
    pub checked_saddles: usize,
    pub issues: Vec<InterferenceIssue>,
}

#[derive(Debug, Clone)]
struct NozzleFootprint {
    #[allow(dead_code)]
    id: String,
    tag: String,
    parent_id: String,
    axial_mm: f64,
    angle_deg: f64,
    radial_offset_mm: f64,
    dn: f64,
    pipe_od_mm: f64,
    flange_od_mm: f64,
    flange_thk_mm: f64,
    repad_od_mm: f64,
    projection_mm: f64,
    is_manhole: bool,
}

impl NozzleFootprint {
    /// 壳体表面开孔/补强外轮廓半径（用于焊缝、鞍座及管口壳面净距）。
    fn shell_radius_mm(&self) -> f64 {
        (self.repad_od_mm.max(self.pipe_od_mm).max(self.dn)) * 0.5
    }

    /// 含法兰外径的最大外包络半径（用于相邻法兰干涉检查）。
    fn outer_radius_mm(&self) -> f64 {
        self.flange_od_mm
            .max(self.repad_od_mm)
            .max(self.pipe_od_mm)
            .max(self.dn)
            * 0.5
    }
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn angle_diff_deg(a: f64, b: f64) -> f64 {
    let mut d = (a - b).rem_euclid(360.0);
    if d > 180.0 {
        d = 360.0 - d;
    }
    d
}

fn shell_outer_radius_and_tn(c: &MainComponent) -> (f64, f64) {
    let d = c
        .params
        .get("diameter_mm")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let tn = c
        .params
        .get("nominal_thickness_mm")
        .or_else(|| c.params.get("thickness_mm"))
        .and_then(|v| v.as_f64())
        .unwrap_or(10.0);
    let basis = c
        .params
        .get("diameter_basis")
        .and_then(|v| v.as_str())
        .unwrap_or("ID");
    let od = if basis.eq_ignore_ascii_case("OD") {
        d
    } else {
        d + 2.0 * tn
    };
    (od * 0.5, tn)
}

fn resolve_nozzle_axial(
    att: &Attachment,
    orientation: &str,
    main_components: &[crate::schema::MainComponent],
    slots: &[Slot],
    origin: &[f64; 3],
) -> Option<f64> {
    if let Some(ax) =
        topology::attachment_target_in_assembly(orientation, att, main_components, slots, origin)
    {
        return Some(ax);
    }
    if orientation.eq_ignore_ascii_case("vertical") {
        att.params
            .get("abs_z_mm")
            .or_else(|| att.params.get("abs_x_mm"))
            .and_then(|v| v.as_f64())
    } else {
        att.params.get("abs_x_mm").and_then(|v| v.as_f64())
    }
}

fn collect_nozzles(
    doc: &Document,
    orientation: &str,
    slots: &[Slot],
    origin: &[f64; 3],
) -> Vec<NozzleFootprint> {
    let Some(a) = doc.assembly() else {
        return Vec::new();
    };
    // 收集关联到管口的补强圈外径
    let mut repad_by_tag: std::collections::HashMap<String, f64> = std::collections::HashMap::new();
    for att in &a.attachments {
        if att.kind == "repad" {
            if let Some(tag) = att.params.get("nozzle_tag").and_then(|v| v.as_str()) {
                if let Some(od) = att.params.get("repad_od_mm").and_then(|v| v.as_f64()) {
                    let entry = repad_by_tag.entry(tag.to_string()).or_insert(0.0);
                    if od > *entry {
                        *entry = od;
                    }
                }
            }
        }
    }

    let mut out = Vec::new();
    for att in &a.attachments {
        if att.kind != "nozzle_manhole" {
            continue;
        }
        let Some(pid) = att.parent_id.as_deref() else {
            continue;
        };
        let Some(axial_mm) =
            resolve_nozzle_axial(att, orientation, &a.main_components, slots, origin)
        else {
            continue;
        };
        let tag = att
            .params
            .get("tag")
            .and_then(|v| v.as_str())
            .unwrap_or(&att.id)
            .to_string();
        let dn = att.params.get("dn").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let pipe_od_mm = att
            .params
            .get("pipe_od_mm")
            .and_then(|v| v.as_f64())
            .unwrap_or(dn);
        let flange_od_mm = att
            .params
            .get("flange_od_mm")
            .and_then(|v| v.as_f64())
            .unwrap_or(pipe_od_mm);
        let flange_thk_mm = att
            .params
            .get("flange_thickness_mm")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let repad_od_mm = repad_by_tag.get(&tag).copied().unwrap_or(0.0);
        let angle_deg = att
            .params
            .get("angle_deg")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let radial_offset_mm = att
            .params
            .get("radial_offset_mm")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0)
            .abs();
        let projection_mm = att
            .params
            .get("projection_mm")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let is_manhole = att
            .params
            .get("is_manhole")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
            || att
                .params
                .get("cover_thickness_mm")
                .and_then(|v| v.as_f64())
                .map(|t| t > 0.0)
                .unwrap_or(false)
            || tag.starts_with('M')
            || tag.starts_with('m');

        out.push(NozzleFootprint {
            id: att.id.clone(),
            tag,
            parent_id: pid.to_string(),
            axial_mm,
            angle_deg,
            radial_offset_mm,
            dn,
            pipe_od_mm,
            flange_od_mm,
            flange_thk_mm,
            repad_od_mm,
            projection_mm,
            is_manhole,
        });
    }
    out
}

/// 纯函数解析法干涉检查（便于无宿主单元测试）。
pub fn analyze(doc: &Document, opts: &CheckOptions) -> CheckReport {
    let mut issues: Vec<InterferenceIssue> = Vec::new();
    let Some(a) = doc.assembly() else {
        return CheckReport {
            ok: true,
            disclaimer: DISCLAIMER,
            error_count: 0,
            warning_count: 0,
            checked_nozzles: 0,
            checked_welds: 0,
            checked_saddles: 0,
            issues,
        };
    };

    let slots = topology::layout(&a.main_components).unwrap_or_default();
    let nozzles = collect_nozzles(doc, &a.orientation, &slots, &a.origin_mm);
    let ins_thk = opts
        .insulation_thickness_mm
        .or(doc.tech_spec.insulation_thickness_mm)
        .unwrap_or(0.0);

    // 辅助映射：主构件 ID -> (外半径, 名义壁厚, 槽位)
    let mut main_info: std::collections::HashMap<&str, (f64, f64, Option<&Slot>, &str)> =
        std::collections::HashMap::new();
    for c in &a.main_components {
        let (ro, tn) = shell_outer_radius_and_tn(c);
        let slot = slots.iter().find(|s| s.id == c.id);
        main_info.insert(c.id.as_str(), (ro, tn, slot, c.kind.as_str()));
    }

    // 1) 管口-管口净距（含补强圈壳面净距 + 法兰外径净距 + 人孔开启净空）
    for i in 0..nozzles.len() {
        for j in (i + 1)..nozzles.len() {
            let n1 = &nozzles[i];
            let n2 = &nozzles[j];
            let Some(&(ro, _, _, kind)) = main_info.get(n1.parent_id.as_str()) else {
                continue;
            };
            if ro <= 0.0 {
                continue;
            }
            let center_dist = if n1.parent_id != n2.parent_id {
                // 跨主构件相邻管口筛查（如筒节端部管口 vs 紧邻封头/锥段管口）：
                // 按筒体世界轴向位置与圆周展开距做保守包络检查
                let dx = n1.axial_mm - n2.axial_mm;
                let a1 = n1.angle_deg * PI / 180.0;
                let a2 = n2.angle_deg * PI / 180.0;
                let is_head_kind = |k: &str| {
                    matches!(
                        k,
                        "elliptical_head" | "dished_head" | "spherical_head" | "flat_head" | "head"
                    )
                };
                let r1 = if n1.radial_offset_mm > 1.0 {
                    n1.radial_offset_mm
                } else if is_head_kind(kind) {
                    0.0
                } else {
                    ro
                };
                let r2 = if n2.radial_offset_mm > 1.0 {
                    n2.radial_offset_mm
                } else if let Some(&(ro2, _, _, kind2)) = main_info.get(n2.parent_id.as_str()) {
                    if is_head_kind(kind2) {
                        0.0
                    } else {
                        ro2
                    }
                } else {
                    ro
                };
                let dy = r1 * a1.cos() - r2 * a2.cos();
                let dz = r1 * a1.sin() - r2 * a2.sin();
                let d3 = (dx * dx + dy * dy + dz * dz).sqrt();
                if d3 > n1.outer_radius_mm() + n2.outer_radius_mm() + opts.min_nozzle_clearance_mm {
                    continue;
                }
                d3
            } else if kind == "shell" || kind == "cone" {
                let dx = n1.axial_mm - n2.axial_mm;
                let d_arc = ro * (angle_diff_deg(n1.angle_deg, n2.angle_deg) * PI / 180.0);
                (dx * dx + d_arc * d_arc).sqrt()
            } else if matches!(
                kind,
                "flat_head" | "elliptical_head" | "dished_head" | "spherical_head"
            ) {
                let a1 = n1.angle_deg * PI / 180.0;
                let a2 = n2.angle_deg * PI / 180.0;
                let dx = n1.radial_offset_mm * a1.cos() - n2.radial_offset_mm * a2.cos();
                let dy = n1.radial_offset_mm * a1.sin() - n2.radial_offset_mm * a2.sin();
                (dx * dx + dy * dy).sqrt()
            } else {
                continue;
            };

            let shell_clear = center_dist - n1.shell_radius_mm() - n2.shell_radius_mm();
            let flange_clear = center_dist - n1.outer_radius_mm() - n2.outer_radius_mm();

            if shell_clear < 0.0 {
                issues.push(InterferenceIssue {
                    severity: "error",
                    kind: "nozzle_nozzle_overlap",
                    items: vec![n1.tag.clone(), n2.tag.clone()],
                    actual_mm: round1(shell_clear),
                    threshold_mm: round1(opts.min_nozzle_clearance_mm),
                    message: format!(
                        "管口 {} 与 {} 壳体开孔/补强圈包络重叠（净距 {:.1} mm）",
                        n1.tag, n2.tag, shell_clear
                    ),
                });
            } else if flange_clear < 0.0 {
                issues.push(InterferenceIssue {
                    severity: "error",
                    kind: "nozzle_flange_overlap",
                    items: vec![n1.tag.clone(), n2.tag.clone()],
                    actual_mm: round1(flange_clear),
                    threshold_mm: round1(opts.min_nozzle_clearance_mm),
                    message: format!(
                        "管口 {} 与 {} 法兰外径包络干涉（净距 {:.1} mm）",
                        n1.tag, n2.tag, flange_clear
                    ),
                });
            } else if shell_clear < opts.min_nozzle_clearance_mm {
                issues.push(InterferenceIssue {
                    severity: "warning",
                    kind: "nozzle_nozzle_clearance",
                    items: vec![n1.tag.clone(), n2.tag.clone()],
                    actual_mm: round1(shell_clear),
                    threshold_mm: round1(opts.min_nozzle_clearance_mm),
                    message: format!(
                        "管口 {} 与 {} 壳面净距 {:.1} mm 小于筛查阈值 {:.0} mm",
                        n1.tag, n2.tag, shell_clear, opts.min_nozzle_clearance_mm
                    ),
                });
            } else if n1.is_manhole || n2.is_manhole {
                let swing_req = 150.0;
                if flange_clear < swing_req {
                    issues.push(InterferenceIssue {
                        severity: "warning",
                        kind: "manhole_swing_clearance",
                        items: vec![n1.tag.clone(), n2.tag.clone()],
                        actual_mm: round1(flange_clear),
                        threshold_mm: swing_req,
                        message: format!(
                            "人孔与相邻管口（{}/{}）法兰外缘净距 {:.1} mm，可能影响人孔盖开启/回转净空（建议 ≥ {:.0} mm）",
                            n1.tag, n2.tag, flange_clear, swing_req
                        ),
                    });
                }
            }
        }
    }

    // 2) 管口-焊缝净距（严格从 welds[] + topology::layout 派生坐标）
    let mut checked_welds = 0usize;
    for w in &a.welds {
        match w.kind.as_str() {
            "girth" => {
                let Some(pair) = w.joint.as_ref().filter(|p| p.len() >= 2) else {
                    continue;
                };
                let s0 = slots.iter().find(|s| s.id == pair[0]);
                let s1 = slots.iter().find(|s| s.id == pair[1]);
                let Some((sa, sb)) = s0.zip(s1) else {
                    continue;
                };
                // 环焊缝坐标：相邻两槽位拼接处
                let seam_x =
                    if (sa.end_mm() - sb.start_mm).abs() <= (sb.end_mm() - sa.start_mm).abs() {
                        sa.end_mm()
                    } else {
                        sb.end_mm()
                    };
                checked_welds += 1;

                for n in &nozzles {
                    if n.parent_id != pair[0] && n.parent_id != pair[1] {
                        continue;
                    }
                    let (ro, tn, kind) = main_info
                        .get(n.parent_id.as_str())
                        .map(|x| (x.0, x.1, x.3))
                        .unwrap_or((0.0, 10.0, "shell"));
                    let threshold = opts
                        .min_weld_clearance_mm
                        .unwrap_or_else(|| (3.0 * tn).max(100.0));
                    let is_head = matches!(
                        kind,
                        "flat_head" | "elliptical_head" | "dished_head" | "spherical_head"
                    );
                    let clear = if kind == "flat_head" && ro > 0.0 {
                        // 平盖管口按径向距封头外缘环焊缝净距判定
                        let r_inner = (ro - tn).max(0.0);
                        r_inner - n.radial_offset_mm - n.shell_radius_mm()
                    } else if is_head && ro > 0.0 {
                        // 成型封头管口按母线近似距切线/环焊缝净距判定
                        let r_inner = (ro - tn).max(0.0);
                        let radial_margin = (r_inner - n.radial_offset_mm).max(0.0);
                        let axial_margin = (n.axial_mm - seam_x).abs();
                        radial_margin.hypot(axial_margin) - n.shell_radius_mm()
                    } else {
                        (n.axial_mm - seam_x).abs() - n.shell_radius_mm()
                    };
                    if clear < 0.0 {
                        issues.push(InterferenceIssue {
                            severity: "error",
                            kind: "nozzle_girth_weld_overlap",
                            items: vec![n.tag.clone(), w.id.clone()],
                            actual_mm: round1(clear),
                            threshold_mm: round1(threshold),
                            message: if is_head {
                                format!(
                                    "封头管口 {} 开孔/补强区压跨边缘环焊缝 {}（径向偏心 {:.0} mm，净距 {:.1} mm）",
                                    n.tag, w.id, n.radial_offset_mm, clear
                                )
                            } else {
                                format!(
                                    "管口 {} 开孔/补强区压跨环焊缝 {}（X={:.0} mm，净距 {:.1} mm）",
                                    n.tag, w.id, seam_x, clear
                                )
                            },
                        });
                    } else if clear < threshold {
                        issues.push(InterferenceIssue {
                            severity: "warning",
                            kind: "nozzle_girth_weld_clearance",
                            items: vec![n.tag.clone(), w.id.clone()],
                            actual_mm: round1(clear),
                            threshold_mm: round1(threshold),
                            message: format!(
                                "管口 {} 距环焊缝 {} 净距 {:.1} mm 小于筛查阈值 {:.0} mm（3δn 且 ≥100 mm）",
                                n.tag, w.id, clear, threshold
                            ),
                        });
                    }
                }
            }
            "longitudinal" => {
                let (Some(cid), Some(ang_w)) = (w.component_id.as_deref(), w.angle_deg) else {
                    continue;
                };
                let Some(&(ro, tn, _, _)) = main_info.get(cid) else {
                    continue;
                };
                if ro <= 0.0 {
                    continue;
                }
                checked_welds += 1;
                let threshold = opts
                    .min_weld_clearance_mm
                    .unwrap_or_else(|| (3.0 * tn).max(100.0));

                for n in &nozzles {
                    if n.parent_id != cid {
                        continue;
                    }
                    let arc_dist = ro * (angle_diff_deg(n.angle_deg, ang_w) * PI / 180.0);
                    let clear = arc_dist - n.shell_radius_mm();
                    if clear < 0.0 {
                        issues.push(InterferenceIssue {
                            severity: "error",
                            kind: "nozzle_long_weld_overlap",
                            items: vec![n.tag.clone(), w.id.clone()],
                            actual_mm: round1(clear),
                            threshold_mm: round1(threshold),
                            message: format!(
                                "管口 {} 开孔/补强区压跨纵焊缝 {}（∠{:.0}°，净距 {:.1} mm）",
                                n.tag, w.id, ang_w, clear
                            ),
                        });
                    } else if clear < threshold {
                        issues.push(InterferenceIssue {
                            severity: "warning",
                            kind: "nozzle_long_weld_clearance",
                            items: vec![n.tag.clone(), w.id.clone()],
                            actual_mm: round1(clear),
                            threshold_mm: round1(threshold),
                            message: format!(
                                "管口 {} 距纵焊缝 {}（∠{:.0}°）弧面净距 {:.1} mm 小于筛查阈值 {:.0} mm",
                                n.tag, w.id, ang_w, clear, threshold
                            ),
                        });
                    }
                }
            }
            _ => {}
        }
    }

    // 3) 管口-鞍座（含耐磨板外扩包角与轴向宽度）
    let mut checked_saddles = 0usize;
    for att in &a.attachments {
        if att.kind != "saddle" {
            continue;
        }
        let Some(pid) = att.parent_id.as_deref() else {
            continue;
        };
        let Some(&(ro, _, slot_opt, _)) = main_info.get(pid) else {
            continue;
        };
        if ro <= 0.0 {
            continue;
        }
        let saddle_x = att
            .params
            .get("abs_x_mm")
            .and_then(|v| v.as_f64())
            .or_else(|| {
                let slot = slot_opt?;
                let a_mm = att.params.get("a_mm").and_then(|v| v.as_f64())?;
                let ref_end = att
                    .params
                    .get("ref_end")
                    .and_then(|v| v.as_str())
                    .unwrap_or("left_tl");
                Some(if ref_end == "right_tl" {
                    slot.end_mm() - a_mm
                } else {
                    slot.start_mm + a_mm
                })
            });
        let Some(sx) = saddle_x else {
            continue;
        };
        checked_saddles += 1;

        let width = att
            .params
            .get("saddle_width_mm")
            .and_then(|v| v.as_f64())
            .unwrap_or(300.0);
        let with_wp = att
            .params
            .get("with_wear_plate")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let eff_half_w = if with_wp {
            let wear_w = att
                .params
                .get("wear_width_mm")
                .and_then(|v| v.as_f64())
                .filter(|&w| w > width)
                .unwrap_or_else(|| {
                    let stype = att
                        .params
                        .get("saddle_type")
                        .and_then(|v| v.as_str())
                        .unwrap_or("BI");
                    let di = (ro * 2.0 - 20.0).max(200.0);
                    catalog::saddle_standard_dims(di, stype)
                        .wear_width_mm
                        .max(width + 100.0)
                });
            wear_w * 0.5
        } else {
            width * 0.5
        };
        let wrap = att
            .params
            .get("wrap_angle_deg")
            .and_then(|v| v.as_f64())
            .unwrap_or(120.0);
        let eff_half_ang = att
            .params
            .get("wear_plate_angle_deg")
            .and_then(|v| v.as_f64())
            .unwrap_or(if with_wp { wrap + 4.0 } else { wrap })
            * 0.5;

        for n in &nozzles {
            if n.parent_id != pid {
                continue;
            }
            let r_n = n.shell_radius_mm();
            let ax_clear = (n.axial_mm - sx).abs() - eff_half_w - r_n;
            // 鞍座位于底部 90°（-Z，与 radial_dir(90°) = [0, 0, -1] 及 saddle.rs 一致）
            let ang_from_bottom = angle_diff_deg(n.angle_deg, 90.0);
            let ang_clear_mm = ro * ((ang_from_bottom - eff_half_ang) * PI / 180.0) - r_n;

            if ax_clear < 0.0 && ang_clear_mm < 0.0 {
                let pen = ax_clear.max(ang_clear_mm);
                issues.push(InterferenceIssue {
                    severity: "error",
                    kind: "nozzle_saddle_overlap",
                    items: vec![n.tag.clone(), att.id.clone()],
                    actual_mm: round1(pen),
                    threshold_mm: round1(opts.min_saddle_clearance_mm),
                    message: format!(
                        "管口 {} 与鞍座 {}（含垫板包角 {:.0}°）空间重叠",
                        n.tag,
                        att.id,
                        eff_half_ang * 2.0
                    ),
                });
            } else {
                let gap = if ax_clear >= 0.0 && ang_clear_mm >= 0.0 {
                    (ax_clear * ax_clear + ang_clear_mm * ang_clear_mm).sqrt()
                } else {
                    ax_clear.max(ang_clear_mm)
                };
                if gap < opts.min_saddle_clearance_mm {
                    issues.push(InterferenceIssue {
                        severity: "warning",
                        kind: "nozzle_saddle_clearance",
                        items: vec![n.tag.clone(), att.id.clone()],
                        actual_mm: round1(gap),
                        threshold_mm: round1(opts.min_saddle_clearance_mm),
                        message: format!(
                            "管口 {} 距鞍座 {} 垫板边缘净距 {:.1} mm 小于筛查阈值 {:.0} mm",
                            n.tag, att.id, gap, opts.min_saddle_clearance_mm
                        ),
                    });
                }
            }
        }
    }

    // 4) 保温层外包络与螺栓拆装净空检查
    if ins_thk > 0.0 {
        for n in &nozzles {
            let min_proj = ins_thk + n.flange_thk_mm + 50.0;
            if n.projection_mm > 0.0 && n.projection_mm < min_proj {
                issues.push(InterferenceIssue {
                    severity: "warning",
                    kind: "insulation_projection_short",
                    items: vec![n.tag.clone()],
                    actual_mm: round1(n.projection_mm),
                    threshold_mm: round1(min_proj),
                    message: format!(
                        "管口 {} 外伸 {:.0} mm 低于保温层({:.0} mm)+法兰厚+50 mm 螺栓拆装净空（建议 ≥ {:.0} mm）",
                        n.tag, n.projection_mm, ins_thk, min_proj
                    ),
                });
            }
        }
    }

    // 5) 工艺与防腐红线联动校核（GB/T 150.4 表 4 PWHT 核对 + 钢衬负压红线）
    let any_pwht_enabled = doc
        .tech_spec
        .chambers
        .iter()
        .any(|ch| ch.pwht.unwrap_or(false));
    let has_vacuum_chamber = doc
        .tech_spec
        .chambers
        .iter()
        .any(|ch| ch.design_pressure_mpa.map(|p| p < 0.0).unwrap_or(false));
    let min_design_temp_c = doc
        .tech_spec
        .chambers
        .iter()
        .filter_map(|ch| ch.design_temp_c)
        .reduce(f64::min);
    let any_stress_corrosion = doc.tech_spec.chambers.iter().any(|ch| {
        ch.extra
            .get("stress_corrosion")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    });
    let any_extreme_hazard = doc
        .tech_spec
        .chambers
        .iter()
        .any(|ch| ch.toxicity_hazard.as_deref() == Some("extreme"));
    let pwht_ctx = catalog::PwhtContext {
        design_temp_c: min_design_temp_c,
        stress_corrosion: any_stress_corrosion,
        extreme_hazard: any_extreme_hazard,
        preheated_100c: false,
    };
    for c in &a.main_components {
        let mat = c
            .params
            .get("material")
            .and_then(|v| v.as_str())
            .unwrap_or("Q345R");
        let tn = c
            .params
            .get("nominal_thickness_mm")
            .or_else(|| c.params.get("thickness_mm"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        if tn > 0.0
            && !any_pwht_enabled
            && catalog::gb150_pwht_required_with_context(mat, tn, pwht_ctx) == Some(true)
        {
            issues.push(InterferenceIssue {
                severity: "warning",
                kind: "pwht_required_but_disabled",
                items: vec![c.id.clone()],
                actual_mm: round1(tn),
                threshold_mm: catalog::gb150_pwht_threshold_mm(mat, pwht_ctx).unwrap_or(0.0),
                message: format!(
                    "主构件 {}（{}，δn={:.1} mm）按 GB/T 150.4-2024 表 4/8.4.3 须进行焊后热处理（PWHT），但技术特性表尚未勾选 PWHT",
                    c.id, mat, tn
                ),
            });
        }
        if has_vacuum_chamber {
            if let Some(lin) = catalog::lining_spec(mat) {
                if !lin.vacuum_safe {
                    issues.push(InterferenceIssue {
                        severity: "error",
                        kind: "lining_vacuum_violation",
                        items: vec![c.id.clone()],
                        actual_mm: lin.default_thickness_mm,
                        threshold_mm: 0.0,
                        message: format!(
                            "主构件 {} 选用 {}（{}）松衬，但技术特性表含负压工况，存在衬里吸瘪脱层风险",
                            c.id, mat, lin.name_cn
                        ),
                    });
                }
            }
        }
    }
    let mut has_rubber_lining = a.main_components.iter().any(|c| {
        c.params
            .get("material")
            .and_then(|v| v.as_str())
            .and_then(catalog::lining_spec)
            .map(|l| crate::builders::lining::is_rubber_lining(l.code))
            .unwrap_or(false)
    });
    for att in &a.attachments {
        let is_lining = att.kind == "lining"
            || (att.kind == "internal"
                && att
                    .params
                    .get("internal_type")
                    .and_then(|v| v.as_str())
                    == Some("lining"));
        if !is_lining {
            continue;
        }
        let lmat = att
            .params
            .get("lining_code")
            .or_else(|| att.params.get("lining_material"))
            .or_else(|| att.params.get("material"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if let Some(lin) = crate::standards::data::materials_data::lookup_lining(lmat)
            .or_else(|| catalog::lining_spec(lmat))
        {
            if has_vacuum_chamber && !lin.vacuum_safe {
                issues.push(InterferenceIssue {
                    severity: "error",
                    kind: "lining_vacuum_violation",
                    items: vec![att.id.clone()],
                    actual_mm: lin.default_thickness_mm,
                    threshold_mm: 0.0,
                    message: format!(
                        "防腐内衬 {} 选用 {}（{}）松衬，但技术特性表含负压工况，存在衬里吸瘪脱层风险",
                        att.id, lmat, lin.name_cn
                    ),
                });
            }
            if crate::builders::lining::is_rubber_lining(lin.code) {
                has_rubber_lining = true;
                // HG/T 20677-2013（推荐性）/ HG/T 20678-2023 / GB/T 18241.1-2014 衬胶设备规范校核
                let layers = att
                    .params
                    .get("lining_layers")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1);
                if layers < 2 {
                    issues.push(InterferenceIssue {
                        severity: "warning",
                        kind: "rubber_lining_single_layer",
                        items: vec![att.id.clone()],
                        actual_mm: layers as f64,
                        threshold_mm: 2.0,
                        message: format!(
                            "衬胶层 {}（{}）当前为单层结构；HG/T 20677-2013 推荐硬胶底层+软胶面层（1~2 层，总厚 3~8 mm），单层硬/半硬胶亦允许（单层软胶建议改双层）",
                            att.id, lin.code
                        ),
                    });
                }
                if let Some(cr) = att.params.get("corner_fillet_r_mm").and_then(|v| v.as_f64()) {
                    if cr < 5.0 {
                        issues.push(InterferenceIssue {
                            severity: "error",
                            kind: "rubber_lining_fillet_too_small",
                            items: vec![att.id.clone()],
                            actual_mm: round1(cr),
                            threshold_mm: 5.0,
                            message: format!(
                                "衬胶层 {} 壳体内转角圆弧半径 R{:.1} mm 小于 HG/T 20678-2023 建议下限 R5.0 mm（推荐 R10 mm；该标准为推荐性标准，R5 条款原文待核）",
                                att.id, cr
                            ),
                        });
                    }
                }
                if let Some(nr) = att.params.get("nozzle_fillet_r_mm").and_then(|v| v.as_f64()) {
                    if nr < 5.0 {
                        issues.push(InterferenceIssue {
                            severity: "error",
                            kind: "rubber_lining_fillet_too_small",
                            items: vec![att.id.clone()],
                            actual_mm: round1(nr),
                            threshold_mm: 5.0,
                            message: format!(
                                "衬胶层 {} 接管及法兰翻边圆弧半径 R{:.1} mm 小于 HG/T 20677-2013 建议下限 R5.0 mm（推荐 R6 mm）",
                                att.id, nr
                            ),
                        });
                    }
                }
                if att.params.get("cover_nozzles").and_then(|v| v.as_bool()) == Some(false)
                    && !nozzles.is_empty()
                {
                    issues.push(InterferenceIssue {
                        severity: "warning",
                        kind: "rubber_lining_no_flange_turnover",
                        items: vec![att.id.clone()],
                        actual_mm: 0.0,
                        threshold_mm: 1.0,
                        message: format!(
                            "衬胶层 {} 未开启管口衬里及法兰密封面翻边，按 HG/T 20677-2013 衬胶层须延伸至接管法兰密封面",
                            att.id
                        ),
                    });
                }
            }
        }
    }
    if has_rubber_lining {
        for n in &nozzles {
            if n.dn > 0.0 && n.dn < 50.0 {
                issues.push(InterferenceIssue {
                    severity: "warning",
                    kind: "rubber_lining_small_nozzle",
                    items: vec![n.tag.clone()],
                    actual_mm: round1(n.dn),
                    threshold_mm: 50.0,
                    message: format!(
                        "衬胶设备管口 {}（DN{:.0}）公称直径小于 DN50，按 HG/T 20678-2023 难以手工衬胶施工，建议加大至 DN50 或改用耐蚀合金/衬塑短管",
                        n.tag, n.dn
                    ),
                });
            }
        }
    }

    // 5b) 搅拌器桨叶与筒体内壁/衬里/内盘管径向净距校核（HG/T 20569-2013）
    let min_shell_di = a
        .main_components
        .iter()
        .filter(|c| c.kind == "shell")
        .map(|c| {
            let (ro, tn) = shell_outer_radius_and_tn(c);
            (ro - tn) * 2.0
        })
        .filter(|&d| d > 0.0)
        .reduce(f64::min);
    let max_lining_thk: f64 = a
        .attachments
        .iter()
        .filter(|t| {
            t.kind == "lining"
                || t.params.get("internal_type").and_then(|v| v.as_str()) == Some("lining")
        })
        .filter_map(|t| {
            t.params
                .get("lining_thickness_mm")
                .or_else(|| t.params.get("thickness_mm"))
                .and_then(|v| v.as_f64())
        })
        .fold(0.0, f64::max);
    let min_inner_coil_id: Option<f64> = a
        .attachments
        .iter()
        .filter(|t| {
            t.kind == "heating_coil"
                && t.params.get("placement").and_then(|v| v.as_str()) != Some("external")
        })
        .filter_map(|t| {
            let cd = t.params.get("coil_diameter_mm").and_then(|v| v.as_f64())?;
            let tod = t.params.get("tube_od_mm").and_then(|v| v.as_f64()).unwrap_or(57.0);
            Some((cd - tod).max(0.0))
        })
        .reduce(f64::min);
    for att in &a.attachments {
        if att.kind != "agitator" {
            continue;
        }
        let imp_d = att
            .params
            .get("impeller_diam_mm")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        if imp_d <= 0.0 {
            continue;
        }
        if let Some(di) = min_shell_di {
            let eff_di = (di - 2.0 * max_lining_thk).max(0.0);
            let radial_clear = (eff_di - imp_d) * 0.5;
            if radial_clear <= 0.0 {
                issues.push(InterferenceIssue {
                    severity: "error",
                    kind: "agitator_shell_overlap",
                    items: vec![att.id.clone()],
                    actual_mm: round1(radial_clear),
                    threshold_mm: 25.0,
                    message: format!(
                        "搅拌器 {} 桨径 Ø{:.0} mm 超出筒体有效内径 Ø{:.0} mm（含衬里），将与筒壁碰撞",
                        att.id, imp_d, eff_di
                    ),
                });
            } else if radial_clear < 25.0 {
                issues.push(InterferenceIssue {
                    severity: "warning",
                    kind: "agitator_shell_clearance",
                    items: vec![att.id.clone()],
                    actual_mm: round1(radial_clear),
                    threshold_mm: 25.0,
                    message: format!(
                        "搅拌器 {} 桨端距筒体/衬里内壁单边间隙仅 {:.1} mm（建议 ≥ 25 mm）",
                        att.id, radial_clear
                    ),
                });
            }
        }
        if let Some(coil_id) = min_inner_coil_id {
            let coil_clear = (coil_id - imp_d) * 0.5;
            if coil_clear <= 0.0 {
                issues.push(InterferenceIssue {
                    severity: "error",
                    kind: "agitator_coil_overlap",
                    items: vec![att.id.clone()],
                    actual_mm: round1(coil_clear),
                    threshold_mm: 40.0,
                    message: format!(
                        "搅拌器 {} 桨径 Ø{:.0} mm 与内盘管内缘 Ø{:.0} mm 发生旋转干涉",
                        att.id, imp_d, coil_id
                    ),
                });
            } else if coil_clear < 40.0 {
                issues.push(InterferenceIssue {
                    severity: "warning",
                    kind: "agitator_coil_clearance",
                    items: vec![att.id.clone()],
                    actual_mm: round1(coil_clear),
                    threshold_mm: 40.0,
                    message: format!(
                        "搅拌器 {} 桨端距内盘管单边净距仅 {:.1} mm（建议 ≥ 40 mm）",
                        att.id, coil_clear
                    ),
                });
            }
        }
    }

    // 6) GB/T 150.3 内压壁厚初算、法兰超压与开孔补强筛查
    let str_rep = crate::strength::evaluate(doc);
    for f in str_rep.findings {
        issues.push(InterferenceIssue {
            severity: f.severity,
            kind: f.kind,
            items: vec![f.item],
            actual_mm: 0.0,
            threshold_mm: 0.0,
            message: f.message,
        });
    }

    let error_count = issues.iter().filter(|i| i.severity == "error").count();
    let warning_count = issues.iter().filter(|i| i.severity == "warning").count();

    CheckReport {
        ok: true,
        disclaimer: DISCLAIMER,
        error_count,
        warning_count,
        checked_nozzles: nozzles.len(),
        checked_welds,
        checked_saddles,
        issues,
    }
}

/// `pv-check-interference` 运行时入口。
pub fn run(params: &Value) -> Result<Value, PluginError> {
    let mut opts = CheckOptions::default();
    if let Some(v) = params
        .get("min_nozzle_clearance_mm")
        .and_then(|x| x.as_f64())
    {
        if v < 0.0 {
            return Err(invalid("min_nozzle_clearance_mm", "净距阈值不能为负"));
        }
        opts.min_nozzle_clearance_mm = v;
    }
    if let Some(v) = params.get("min_weld_clearance_mm").and_then(|x| x.as_f64()) {
        if v < 0.0 {
            return Err(invalid("min_weld_clearance_mm", "焊缝净距阈值不能为负"));
        }
        opts.min_weld_clearance_mm = Some(v);
    }
    if let Some(v) = params
        .get("min_saddle_clearance_mm")
        .and_then(|x| x.as_f64())
    {
        if v < 0.0 {
            return Err(invalid("min_saddle_clearance_mm", "鞍座净距阈值不能为负"));
        }
        opts.min_saddle_clearance_mm = v;
    }
    if let Some(v) = params
        .get("insulation_thickness_mm")
        .and_then(|x| x.as_f64())
    {
        if v < 0.0 {
            return Err(invalid("insulation_thickness_mm", "保温层厚度不能为负"));
        }
        opts.insulation_thickness_mm = Some(v);
    }

    let snap = store::load()?;
    let doc = snap.document.unwrap_or_default();
    let report = analyze(&doc, &opts);
    serde_json::to_value(&report).map_err(|e| invalid("report", format!("序列化失败：{e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{Attachment, Document, MainComponent, Weld};
    use serde_json::{json, Map};

    fn sample_vessel() -> Document {
        let mut doc = Document::default();
        doc.tech_spec.insulation_thickness_mm = Some(80.0);
        let a = doc.assembly_mut();
        a.main_components.push(MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "SHELL_DN2000_c1".into(),
            params: json!({
                "diameter_basis": "ID",
                "diameter_mm": 2000.0,
                "nominal_thickness_mm": 14.0,
                "length_mm": 4000.0
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        a.main_components.push(MainComponent {
            id: "head_right".into(),
            kind: "elliptical_head".into(),
            component: "HEAD_EHA_DN2000_c2".into(),
            params: json!({
                "diameter_basis": "ID",
                "diameter_mm": 2000.0,
                "nominal_thickness_mm": 14.0,
                "straight_flange_mm": 40.0,
                "direction": "+X"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        a.welds.push(Weld {
            id: "w_long_1".into(),
            kind: "longitudinal".into(),
            joint: None,
            component_id: Some("shell_1".into()),
            attachment_id: None,
            angle_deg: Some(0.0),
            detection_ratio_pct: Some(20.0),
            grade: Some("III".into()),
            extra: Map::new(),
        });
        a.welds.push(Weld {
            id: "w_girth_1".into(),
            kind: "girth".into(),
            joint: Some(vec!["shell_1".into(), "head_right".into()]),
            component_id: None,
            attachment_id: None,
            angle_deg: None,
            detection_ratio_pct: Some(20.0),
            grade: Some("III".into()),
            extra: Map::new(),
        });
        a.attachments.push(Attachment {
            id: "saddle_1".into(),
            kind: "saddle".into(),
            parent_id: Some("shell_1".into()),
            component: Some("SADDLE_1".into()),
            params: json!({
                "a_mm": 600.0,
                "ref_end": "left_tl",
                "saddle_width_mm": 300.0,
                "wrap_angle_deg": 120.0,
                "with_wear_plate": true
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        doc
    }

    #[test]
    fn detects_weld_saddle_nozzle_and_insulation_issues() {
        let mut doc = sample_vessel();
        let a = doc.assembly_mut();
        // N1 压跨 0° 纵焊缝且外伸被 80mm 保温层埋没
        a.attachments.push(Attachment {
            id: "n1".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("shell_1".into()),
            component: Some("NOZZLE_N1".into()),
            params: json!({
                "tag": "N1",
                "dn": 100.0,
                "pipe_od_mm": 114.3,
                "flange_od_mm": 220.0,
                "flange_thickness_mm": 22.0,
                "angle_deg": 1.0,
                "axial_pos_mm": 2000.0,
                "axial_ref": "left_tl",
                "projection_mm": 120.0
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        // N2 压在底部 90° 鞍座上
        a.attachments.push(Attachment {
            id: "n2".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("shell_1".into()),
            component: Some("NOZZLE_N2".into()),
            params: json!({
                "tag": "N2",
                "dn": 150.0,
                "pipe_od_mm": 168.3,
                "flange_od_mm": 285.0,
                "flange_thickness_mm": 24.0,
                "angle_deg": 90.0,
                "axial_pos_mm": 600.0,
                "axial_ref": "left_tl",
                "projection_mm": 250.0
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        // N3 位于水平腰侧 180°（与鞍座轴向重合但周向距 132° 垫板边缘仍有 24° 安全弧距），不得误报鞍座重叠
        a.attachments.push(Attachment {
            id: "n3".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("shell_1".into()),
            component: Some("NOZZLE_N3".into()),
            params: json!({
                "tag": "N3",
                "dn": 100.0,
                "pipe_od_mm": 114.3,
                "flange_od_mm": 220.0,
                "flange_thickness_mm": 20.0,
                "angle_deg": 180.0,
                "axial_pos_mm": 600.0,
                "axial_ref": "left_tl",
                "projection_mm": 250.0
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });

        let r = analyze(&doc, &CheckOptions::default());
        assert!(r
            .issues
            .iter()
            .any(|i| i.kind == "nozzle_long_weld_overlap"));
        assert!(r.issues.iter().any(|i| {
            i.kind == "nozzle_saddle_overlap" && i.items.iter().any(|s| s == "N2")
        }));
        assert!(!r.issues.iter().any(|i| {
            i.kind == "nozzle_saddle_overlap" && i.items.iter().any(|s| s == "N3")
        }));
        assert!(r
            .issues
            .iter()
            .any(|i| i.kind == "insulation_projection_short"));
        assert_eq!(r.checked_nozzles, 3);
        assert_eq!(r.checked_welds, 2);
        assert_eq!(r.checked_saddles, 1);
    }

    #[test]
    fn clean_vessel_has_zero_issues() {
        let mut doc = sample_vessel();
        doc.assembly_mut().attachments.push(Attachment {
            id: "n1".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("shell_1".into()),
            component: Some("NOZZLE_N1".into()),
            params: json!({
                "tag": "N1",
                "dn": 100.0,
                "pipe_od_mm": 114.3,
                "flange_od_mm": 220.0,
                "flange_thickness_mm": 22.0,
                "angle_deg": 90.0,
                "axial_pos_mm": 2000.0,
                "axial_ref": "left_tl",
                "projection_mm": 250.0
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        let r = analyze(&doc, &CheckOptions::default());
        assert_eq!(r.error_count, 0);
        assert_eq!(r.warning_count, 0);
    }

    #[test]
    fn flat_head_nozzles_use_radial_weld_clearance_and_pairwise_check() {
        let mut doc = Document::default();
        let a = doc.assembly_mut();
        a.orientation = "vertical".into();
        a.main_components.push(MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "SHELL_DN3500_c1".into(),
            params: json!({
                "diameter_basis": "ID",
                "diameter_mm": 3500.0,
                "nominal_thickness_mm": 10.0,
                "length_mm": 6800.0
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        a.main_components.push(MainComponent {
            id: "head_2".into(),
            kind: "flat_head".into(),
            component: "HEAD_FLAT_DN3500_c2".into(),
            params: json!({
                "diameter_basis": "ID",
                "diameter_mm": 3500.0,
                "thickness_mm": 10.0,
                "direction": "+X"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        a.welds.push(Weld {
            id: "w_girth_2".into(),
            kind: "girth".into(),
            joint: Some(vec!["shell_1".into(), "head_2".into()]),
            component_id: None,
            attachment_id: None,
            angle_deg: None,
            detection_ratio_pct: Some(20.0),
            grade: Some("II".into()),
            extra: Map::new(),
        });
        // N3 位于上平盖中心, M1 位于偏心 1050 mm -> 均不压跨环焊缝，也不互相干涉
        a.attachments.push(Attachment {
            id: "nozzle_3".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("head_2".into()),
            component: Some("NOZZLE_N3".into()),
            params: json!({
                "tag": "N3",
                "dn": 300.0,
                "pipe_od_mm": 323.9,
                "flange_od_mm": 445.0,
                "angle_deg": 0.0,
                "radial_offset_mm": 0.0,
                "abs_z_mm": 6810.0
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        a.attachments.push(Attachment {
            id: "manhole_1".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("head_2".into()),
            component: Some("MANHOLE_M1".into()),
            params: json!({
                "tag": "M1",
                "dn": 500.0,
                "pipe_od_mm": 530.0,
                "flange_od_mm": 715.0,
                "angle_deg": 270.0,
                "radial_offset_mm": 1050.0,
                "abs_z_mm": 6810.0,
                "is_manhole": true
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });

        let clean = analyze(&doc, &CheckOptions::default());
        assert_eq!(clean.error_count, 0, "平盖中心与合理偏心人孔不应误报压跨环焊缝: {:?}", clean.issues);
        assert_eq!(clean.warning_count, 0, "合理净距不应误报警告: {:?}", clean.issues);

        // 再加一个紧贴平盖边缘且压跨环焊缝的管口 N4 (r=1600, OD=323.9 -> 1750 - 1600 - 161.95 < 0)
        doc.assembly_mut().attachments.push(Attachment {
            id: "nozzle_4".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("head_2".into()),
            component: Some("NOZZLE_N4".into()),
            params: json!({
                "tag": "N4",
                "dn": 300.0,
                "pipe_od_mm": 323.9,
                "flange_od_mm": 445.0,
                "angle_deg": 90.0,
                "radial_offset_mm": 1600.0,
                "abs_z_mm": 6810.0
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        // 再加一个与 N3 重叠的管口 N5 (r=120)
        doc.assembly_mut().attachments.push(Attachment {
            id: "nozzle_5".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("head_2".into()),
            component: Some("NOZZLE_N5".into()),
            params: json!({
                "tag": "N5",
                "dn": 150.0,
                "pipe_od_mm": 168.3,
                "flange_od_mm": 285.0,
                "angle_deg": 0.0,
                "radial_offset_mm": 120.0,
                "abs_z_mm": 6810.0
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });

        let bad = analyze(&doc, &CheckOptions::default());
        assert!(bad.issues.iter().any(|i| i.kind == "nozzle_girth_weld_overlap" && i.items.contains(&"N4".to_string())));
        assert!(bad.issues.iter().any(|i| i.kind == "nozzle_nozzle_overlap" && i.items.contains(&"N5".to_string())));
    }

    #[test]
    fn detects_rubber_lining_standard_violations() {
        let mut doc = sample_vessel();
        let a = doc.assembly_mut();
        a.attachments.push(Attachment {
            id: "lining_1".into(),
            kind: "lining".into(),
            parent_id: Some("shell_1".into()),
            component: Some("LINING_IIR_c3".into()),
            params: json!({
                "internal_type": "lining",
                "lining_code": "IIR",
                "lining_layers": 1,
                "corner_fillet_r_mm": 3.0,
                "nozzle_fillet_r_mm": 4.0,
                "cover_nozzles": false
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        a.attachments.push(Attachment {
            id: "n_small".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("shell_1".into()),
            component: Some("NOZZLE_N9".into()),
            params: json!({
                "tag": "N9",
                "dn": 25.0,
                "pipe_od_mm": 32.0,
                "flange_od_mm": 115.0,
                "angle_deg": 90.0,
                "axial_pos_mm": 2000.0,
                "axial_ref": "left_tl",
                "projection_mm": 200.0
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        let rep = analyze(&doc, &CheckOptions::default());
        assert!(rep.issues.iter().any(|i| i.kind == "rubber_lining_single_layer"));
        assert!(rep.issues.iter().any(|i| i.kind == "rubber_lining_fillet_too_small"));
        assert!(rep.issues.iter().any(|i| i.kind == "rubber_lining_no_flange_turnover"));
        assert!(rep.issues.iter().any(|i| i.kind == "rubber_lining_small_nozzle"));
    }

    #[test]
    fn cross_parent_adjacent_nozzles_are_checked() {
        let mut doc = Document::default();
        let a = doc.assembly_mut();
        a.main_components.push(MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "筒节1".into(),
            params: json!({
                "diameter_mm": 1600.0,
                "nominal_thickness_mm": 12.0,
                "length_mm": 2000.0
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        a.main_components.push(MainComponent {
            id: "head_2".into(),
            kind: "elliptical_head".into(),
            component: "右封头".into(),
            params: json!({
                "diameter_mm": 1600.0,
                "nominal_thickness_mm": 12.0,
                "straight_flange_mm": 40.0,
                "direction": "+X"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        a.attachments.push(Attachment {
            id: "noz_s".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("shell_1".into()),
            component: Some("NOZZLE_N1".into()),
            params: json!({
                "tag": "N1",
                "dn": 100.0,
                "pipe_od_mm": 114.3,
                "flange_od_mm": 215.0,
                "angle_deg": 0.0,
                "axial_pos_mm": 1960.0,
                "axial_ref": "left_tl",
                "projection_mm": 200.0
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        a.attachments.push(Attachment {
            id: "noz_h".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("head_2".into()),
            component: Some("NOZZLE_N2".into()),
            params: json!({
                "tag": "N2",
                "dn": 100.0,
                "pipe_od_mm": 114.3,
                "flange_od_mm": 215.0,
                "angle_deg": 0.0,
                "radial_offset_mm": 780.0,
                "projection_mm": 200.0
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        });
        let rep = analyze(&doc, &CheckOptions::default());
        assert!(
            rep.issues.iter().any(|i| i.items.contains(&"N1".to_string()) && i.items.contains(&"N2".to_string())),
            "跨主构件相邻管口应触发干涉/净距告警，实际 issues={:?}",
            rep.issues
        );
    }
}
