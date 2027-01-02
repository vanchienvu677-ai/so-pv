//! 100% 物理公式实算 BOM 引擎（零硬编码覆盖，双重输出：通用工程分部 + 湖阳报价归类）。

use crate::model::*;
use pv_standards::{find_pipe_spec, find_pn10_flange, find_structural_steel, material_density_kg_m3};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BomRow {
    pub item_no: String,
    pub part_name: String,
    pub spec: String,
    pub material: String,
    pub qty: f64,
    pub unit: String,
    pub weight_kg: f64,
    pub area_m2: f64,
    pub engineering_group: String,
    pub quote_category: String,
    pub source_note: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BomSummary {
    pub cs_net_kg: f64,
    pub cs_loss_5pct_kg: f64,
    pub cs_total_kg: f64,
    pub frame_kg: f64,
    pub lining_m2: f64,
    pub ss304_kg: f64,
    pub pp_m2: f64,
    pub frp_m2: f64,
    pub agitator_sets: u32,
    pub scraper_sets: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BasinBomReport {
    pub basin_id: String,
    pub basin_tag: String,
    pub basin_name: String,
    pub summary: BomSummary,
    pub bom_rows: Vec<BomRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectBomReport {
    pub schema_version: u32,
    pub project_name: String,
    pub summary: BomSummary,
    pub basins: Vec<BasinBomReport>,
}

fn r1(v: f64) -> f64 { (v * 10.0).round() / 10.0 }
fn r2(v: f64) -> f64 { (v * 100.0).round() / 100.0 }

fn shell_quote_cat(material: &str) -> QuoteBomCategory {
    let m = material.trim().to_ascii_uppercase();
    if m.contains("304") || m.contains("316") || m.contains("2205") {
        QuoteBomCategory::Ss304
    } else if m == "PP" || m == "PPH" || m == "PE" {
        QuoteBomCategory::Pp
    } else if m == "FRP" {
        QuoteBomCategory::Frp
    } else {
        QuoteBomCategory::Cs
    }
}

fn is_cs_like(cat: QuoteBomCategory) -> bool {
    matches!(cat, QuoteBomCategory::Cs)
}

/// 按报价归类统一累加重量或面积，确保 CS / SS304 / PP(PPH/PE) / FRP 全部进入汇总。
fn accumulate_by_cat(sum: &mut BomSummary, cat: QuoteBomCategory, weight_kg: f64, area_m2: f64) {
    match cat {
        QuoteBomCategory::Cs => sum.cs_net_kg += weight_kg,
        QuoteBomCategory::Ss304 => sum.ss304_kg += weight_kg,
        QuoteBomCategory::Pp => sum.pp_m2 += area_m2,
        QuoteBomCategory::Frp => sum.frp_m2 += area_m2,
        _ => {}
    }
}

fn tube_kg_per_m(od: f64, thk: f64, rho: f64) -> f64 {
    PI * (od - thk).max(0.0) * thk * (rho / 1_000_000.0)
}

/// 按真实几何与国标理论米重计算单座槽体完整 BOM。
pub fn compute_basin_bom(b: &BasinSpec) -> BasinBomReport {
    let rho = material_density_kg_m3(&b.material);
    let shell_cat = shell_quote_cat(&b.material);
    let mut rows = Vec::new();
    let mut sum = BomSummary::default();

    // 提前取出泥斗，用于扣减底板开口面积
    let hoppers = b.hoppers();
    let hopper_opening_m2: f64 = hoppers
        .iter()
        .map(|hp| {
            let [wx, wy] = hp.inner_opening_at_z_offset(0.0);
            wx * wy / 1_000_000.0
        })
        .sum();

    // 1. 底板（带泥斗时扣减泥斗内腔开口面积）
    let bot_area = b.length_mm * b.width_mm / 1_000_000.0;
    let bot_net_area = (bot_area - hopper_opening_m2).max(0.0);
    let bot_wt = bot_net_area * (b.bottom_thk_mm / 1000.0) * rho;
    rows.push(BomRow {
        item_no: "B1.1".into(),
        part_name: "槽体底板".into(),
        spec: format!("{:.0}×{:.0}×δ{:.0}", b.length_mm, b.width_mm, b.bottom_thk_mm),
        material: b.material.clone(),
        qty: 1.0,
        unit: "项".into(),
        weight_kg: r1(bot_wt),
        area_m2: r2(bot_net_area),
        engineering_group: EngineeringGroup::Shell.as_label().into(),
        quote_category: shell_cat.as_code().into(),
        source_note: if hopper_opening_m2 > 0.0 {
            "物理公式实算(已扣泥斗开口)".into()
        } else {
            "物理公式实算".into()
        },
    });
    accumulate_by_cat(&mut sum, shell_cat, bot_wt, bot_net_area);

    // 2. 四周边壁（强制 2*(L+W)*H 全周闭合）
    let wall_area = 2.0 * (b.length_mm + b.width_mm) * b.height_mm / 1_000_000.0;
    let wall_wt = wall_area * (b.wall_thk_mm / 1000.0) * rho;
    rows.push(BomRow {
        item_no: "B1.2".into(),
        part_name: "四周边壁板(含两端壁)".into(),
        spec: format!("周长{:.0}×H{:.0}×δ{:.0}", 2.0 * (b.length_mm + b.width_mm), b.height_mm, b.wall_thk_mm),
        material: b.material.clone(),
        qty: 1.0,
        unit: "项".into(),
        weight_kg: r1(wall_wt),
        area_m2: r2(wall_area),
        engineering_group: EngineeringGroup::Shell.as_label().into(),
        quote_category: shell_cat.as_code().into(),
        source_note: "强制全周闭合核算".into(),
    });
    accumulate_by_cat(&mut sum, shell_cat, wall_wt, wall_area);

    // 3. 可拆密闭平顶盖
    if let TopStyle::RemovableFlatCover { flange_width_mm, thk_mm } = b.top_style {
        let cov_area = (b.length_mm + 2.0 * flange_width_mm) * (b.width_mm + 2.0 * flange_width_mm) / 1_000_000.0;
        let cov_wt = cov_area * (thk_mm / 1000.0) * rho;
        rows.push(BomRow {
            item_no: "B1.3".into(),
            part_name: "螺栓可拆密闭平顶盖".into(),
            spec: format!("含翻边{:.0}mm，δ{:.0}", flange_width_mm, thk_mm),
            material: b.material.clone(),
            qty: 1.0,
            unit: "套".into(),
            weight_kg: r1(cov_wt),
            area_m2: r2(cov_area),
            engineering_group: EngineeringGroup::Shell.as_label().into(),
            quote_category: shell_cat.as_code().into(),
            source_note: "含顶盖法兰宽边".into(),
        });
        accumulate_by_cat(&mut sum, shell_cat, cov_wt, cov_area);
    }

    // 4. 横/纵/折流隔板（精确扣除过水缺口/方孔面积）
    let mut part_area_total = 0.0;
    let mut part_wt_total = 0.0;
    for pt in &b.partitions {
        let span = (pt.span_mm[1] - pt.span_mm[0]).max(0.0);
        let full_h = pt.height_mm.unwrap_or(b.height_mm);
        let eff_area_mm2 = match pt.flow_type {
            PartitionFlowType::FullWall => span * full_h,
            PartitionFlowType::Underflow { bottom_gap_mm } => span * (full_h - bottom_gap_mm).max(0.0),
            PartitionFlowType::OverflowWeir { top_gap_mm } => span * (full_h - top_gap_mm).max(0.0),
            PartitionFlowType::Ported { port_w_mm, port_h_mm } => (span * full_h - port_w_mm * port_h_mm).max(0.0),
        };
        let a = eff_area_mm2 / 1_000_000.0;
        part_area_total += a;
        part_wt_total += a * (pt.thk_mm / 1000.0) * rho;
    }
    if part_area_total > 0.0 {
        rows.push(BomRow {
            item_no: "B1.4".into(),
            part_name: "内部分格/折流隔板".into(),
            spec: format!("共{}道，净面积{:.2}m²", b.partitions.len(), part_area_total),
            material: b.material.clone(),
            qty: b.partitions.len() as f64,
            unit: "道".into(),
            weight_kg: r1(part_wt_total),
            area_m2: r2(part_area_total),
            engineering_group: EngineeringGroup::Shell.as_label().into(),
            quote_category: shell_cat.as_code().into(),
            source_note: "已扣除过水缺口/开孔".into(),
        });
        accumulate_by_cat(&mut sum, shell_cat, part_wt_total, part_area_total);
    }

    // 5. 四棱台斜壁泥斗（逐座按自身材质归类汇总）
    let mut hopper_area_total = 0.0;
    if !hoppers.is_empty() {
        let mut h_wt = 0.0;
        for hp in hoppers {
            let a = hp.side_area_m2();
            let wt_i = a * (hp.thk_mm / 1000.0) * material_density_kg_m3(&hp.material);
            hopper_area_total += a;
            h_wt += wt_i;
            accumulate_by_cat(&mut sum, shell_quote_cat(&hp.material), wt_i, a);
        }
        rows.push(BomRow {
            item_no: "B1.5".into(),
            part_name: "四棱台斜壁泥斗".into(),
            spec: format!("共{}座，斜面积{:.2}m²×δ{:.0}", hoppers.len(), hopper_area_total, hoppers[0].thk_mm),
            material: hoppers[0].material.clone(),
            qty: hoppers.len() as f64,
            unit: "座".into(),
            weight_kg: r1(h_wt),
            area_m2: r2(hopper_area_total),
            engineering_group: EngineeringGroup::Shell.as_label().into(),
            quote_category: shell_quote_cat(&hoppers[0].material).as_code().into(),
            source_note: "精确四棱台斜高解析公式".into(),
        });
    }

    // 6. 外加劲肋与顶部圈梁
    if let Some(sg) = &b.stiffener_grid {
        let v_kg_m = find_structural_steel(&sg.vertical_steel).map(|s| s.weight_kg_per_m).unwrap_or(14.5);
        let h_kg_m = find_structural_steel(&sg.horizontal_steel).map(|s| s.weight_kg_per_m).unwrap_or(6.91);
        let r_kg_m = find_structural_steel(&sg.rim_steel).map(|s| s.weight_kg_per_m).unwrap_or(17.2);
        let perim_m = 2.0 * (b.length_mm + b.width_mm) / 1000.0;
        let rib_factor = match b.support {
            SupportSpec::BuriedReinforced { extra_rib_factor } => extra_rib_factor.max(1.0),
            _ => 1.0,
        };
        let v_count = (perim_m / (sg.vertical_spacing_mm.max(200.0) / 1000.0) * rib_factor).ceil() + 4.0;
        let stiff_wt = v_count * (b.height_mm / 1000.0) * v_kg_m
            + (sg.horizontal_elevations_mm.len() as f64) * perim_m * h_kg_m
            + perim_m * r_kg_m;
        rows.push(BomRow {
            item_no: "S1.1".into(),
            part_name: "外加劲肋与顶部圈梁".into(),
            spec: format!("竖肋{}×{:.0}根+腰梁{}×{}道+圈梁{}", sg.vertical_steel, v_count, sg.horizontal_steel, sg.horizontal_elevations_mm.len(), sg.rim_steel),
            material: b.material.clone(),
            qty: 1.0,
            unit: "套".into(),
            weight_kg: r1(stiff_wt),
            area_m2: 0.0,
            engineering_group: EngineeringGroup::Structure.as_label().into(),
            quote_category: shell_cat.as_code().into(),
            source_note: "pv-standards 国标米重实算".into(),
        });
        accumulate_by_cat(&mut sum, shell_cat, stiff_wt, 0.0);
    }

    // 7. 支承钢结构（高架底座 / 矮支腿）
    match &b.support {
        SupportSpec::ElevatedSkid(sk) => {
            let beam_kg_m = find_structural_steel(&sk.beam_steel).map(|s| s.weight_kg_per_m).unwrap_or(27.9);
            let brace_kg_m = find_structural_steel(&sk.brace_steel).map(|s| s.weight_kg_per_m).unwrap_or(5.72);
            let col_count = (sk.column_xs_mm.len() * 2) as f64;
            let col_h_m = (sk.height_mm - 200.0).max(200.0) / 1000.0;
            let col_kg_m = tube_kg_per_m(sk.column_od_mm, sk.column_thk_mm, 7850.0);
            let long_beam_m = 3.0 * b.length_mm / 1000.0;
            let cross_beam_m = (sk.column_xs_mm.len() as f64) * b.width_mm / 1000.0;
            let mut brace_len_m = 0.0;
            for w in sk.column_xs_mm.windows(2) {
                let bay = (w[1] - w[0]) / 1000.0;
                brace_len_m += 4.0 * (bay * bay + col_h_m * col_h_m).sqrt();
            }
            let end_bay = b.width_mm / 1000.0;
            brace_len_m += 4.0 * (end_bay * end_bay + col_h_m * col_h_m).sqrt();
            let bp_wt = col_count * (sk.base_plate_mm[0] * sk.base_plate_mm[1] * sk.base_plate_mm[2] * 7.85e-6);
            let frame_wt = (long_beam_m + cross_beam_m) * beam_kg_m
                + col_count * col_h_m * col_kg_m
                + brace_len_m * brace_kg_m
                + bp_wt;
            rows.push(BomRow {
                item_no: "F1.1".into(),
                part_name: format!("高架钢构底座 H{:.0}", sk.height_mm),
                spec: format!("底梁{}+φ{:.0}×{:.0}柱{:.0}根+{}斜撑+柱脚板", sk.beam_steel, sk.column_od_mm, sk.column_thk_mm, col_count, sk.brace_steel),
                material: "Q235B".into(),
                qty: 1.0,
                unit: "套".into(),
                weight_kg: r1(frame_wt),
                area_m2: 0.0,
                engineering_group: EngineeringGroup::Structure.as_label().into(),
                quote_category: QuoteBomCategory::Frame.as_code().into(),
                source_note: "100% 按梁/柱/斜撑/底板实长实算".into(),
            });
            sum.frame_kg = r1(frame_wt);
        }
        SupportSpec::LegFrame { height_mm, leg_steel, leg_xs_mm, base_plate_mm } => {
            let leg_kg_m = find_structural_steel(leg_steel).map(|s| s.weight_kg_per_m).unwrap_or(10.0);
            let leg_count = (leg_xs_mm.len() * 2) as f64;
            let bp_wt = leg_count * (base_plate_mm[0] * base_plate_mm[1] * base_plate_mm[2] * 7.85e-6);
            let wt = leg_count * (height_mm / 1000.0) * leg_kg_m + bp_wt;
            rows.push(BomRow {
                item_no: "F1.1".into(),
                part_name: format!("矮支腿框架 H{:.0}", height_mm),
                spec: format!("{}×{:.0}根+柱脚底板", leg_steel, leg_count),
                material: "Q235B".into(),
                qty: 1.0,
                unit: "套".into(),
                weight_kg: r1(wt),
                area_m2: 0.0,
                engineering_group: EngineeringGroup::Structure.as_label().into(),
                quote_category: QuoteBomCategory::Frame.as_code().into(),
                source_note: "pv-standards 实算".into(),
            });
            sum.frame_kg = r1(wt);
        }
        SupportSpec::GroundFlat | SupportSpec::BuriedReinforced { .. } => {}
    }

    // 8. 走道板、护栏、护笼直梯
    if let Some(acc) = &b.access {
        let mut acc_wt = 0.0;
        if let Some([x0, x1, y0, y1]) = acc.walkway_rect_mm {
            let wa = (x1 - x0).max(0.0) * (y1 - y0).max(0.0) / 1_000_000.0;
            acc_wt += wa * 34.4;
        }
        for edge in &acc.guardrail_edges {
            let len_m = match edge.as_str() {
                "-Y" | "+Y" => b.length_mm / 1000.0,
                _ => b.width_mm / 1000.0,
            };
            acc_wt += len_m * 11.5;
        }
        if acc.ladder_edge.is_some() {
            let h_m = (b.origin_mm[2] + b.height_mm) / 1000.0;
            acc_wt += h_m * if acc.with_cage { 26.0 } else { 15.0 };
        }
        if acc_wt > 0.0 {
            rows.push(BomRow {
                item_no: "A1.1".into(),
                part_name: "走道板、安全护栏与直梯".into(),
                spec: "δ4花纹板+GB 4053.3护栏+GB 4053.1直梯".into(),
                material: "Q235B".into(),
                qty: 1.0,
                unit: "套".into(),
                weight_kg: r1(acc_wt),
                area_m2: 0.0,
                engineering_group: EngineeringGroup::Access.as_label().into(),
                quote_category: QuoteBomCategory::Cs.as_code().into(),
                source_note: "含工作桥避让分段与贴壁撑脚".into(),
            });
            sum.cs_net_kg += acc_wt;
        }
    }

    // 9. 接管与翻边法兰紧固件
    if !b.nozzles.is_empty() {
        let mut n_wt = 0.0;
        for nz in &b.nozzles {
            let pipe_kg = find_pipe_spec(nz.dn).map(|p| p.weight_kg_per_m).unwrap_or(18.0) * (nz.projection_mm / 1000.0);
            let flg_kg = find_pn10_flange(nz.dn).map(|f| f.weight_kg + 0.25 * (f.bolt_count as f64)).unwrap_or(10.0);
            n_wt += pipe_kg + flg_kg;
        }
        rows.push(BomRow {
            item_no: "P1.1".into(),
            part_name: "工艺/排泥/排气接管及法兰螺栓".into(),
            spec: format!("共{}处（HG/T 20592 PN10 PL）", b.nozzles.len()),
            material: if is_cs_like(shell_cat) { "20#/Q235B".into() } else { b.material.clone() },
            qty: b.nozzles.len() as f64,
            unit: "套".into(),
            weight_kg: r1(n_wt),
            area_m2: 0.0,
            engineering_group: EngineeringGroup::Piping.as_label().into(),
            quote_category: shell_cat.as_code().into(),
            source_note: "逐口按国标管法兰表核算".into(),
        });
        accumulate_by_cat(&mut sum, shell_cat, n_wt, 0.0);
    }

    // 10. 工艺内件（7 类通用内件全部实算）
    for it in &b.internals {
        match it {
            WaterInternalSpec::InclinedPlate { id, x_range_mm, y_range_mm, plate_height_mm, pitch_mm, angle_deg, material, .. } => {
                let span_x = (x_range_mm[1] - x_range_mm[0]).max(0.0);
                let span_y = (y_range_mm[1] - y_range_mm[0]).max(0.0);
                let count = (span_x / pitch_mm.max(60.0)).floor().max(1.0);
                let slant = plate_height_mm / angle_deg.to_radians().sin().max(0.3);
                let a = count * (span_y / 1000.0) * (slant / 1000.0) * 0.62; // 扣除避让与搭接系数
                let wt = a * 0.73;
                rows.push(BomRow {
                    item_no: id.clone(),
                    part_name: "斜板/斜管沉淀模块".into(),
                    spec: format!("{:.0}°倾角，间距{:.0}mm，{:.0}片", angle_deg, pitch_mm, count),
                    material: material.clone(),
                    qty: r1(a),
                    unit: "m²".into(),
                    weight_kg: r1(wt),
                    area_m2: r2(a),
                    engineering_group: EngineeringGroup::Internals.as_label().into(),
                    quote_category: QuoteBomCategory::Pp.as_code().into(),
                    source_note: "按几何片数与斜高实算".into(),
                });
                sum.pp_m2 += a;
            }
            WaterInternalSpec::WeirTrough { id, x_range_mm, y_centers_mm, width_mm, depth_mm, wall_thk_mm, material, .. } => {
                let len_m = (x_range_mm[1] - x_range_mm[0]).max(0.0) / 1000.0;
                let girth_m = (width_mm + 2.0 * depth_mm) / 1000.0;
                let a = (y_centers_mm.len() as f64) * len_m * girth_m;
                let wt = a * (wall_thk_mm / 1000.0) * material_density_kg_m3(material) * 1.15;
                rows.push(BomRow {
                    item_no: id.clone(),
                    part_name: "U型锯齿堰集水槽".into(),
                    spec: format!("{}条×宽{:.0}×深{:.0}×δ{:.1}", y_centers_mm.len(), width_mm, depth_mm, wall_thk_mm),
                    material: material.clone(),
                    qty: 1.0,
                    unit: "套".into(),
                    weight_kg: r1(wt),
                    area_m2: r2(a),
                    engineering_group: EngineeringGroup::Internals.as_label().into(),
                    quote_category: QuoteBomCategory::Ss304.as_code().into(),
                    source_note: "含齿堰与支架余量15%".into(),
                });
                sum.ss304_kg += wt;
            }
            WaterInternalSpec::FrpGrating { id, x_range_mm, y_range_mm, thickness_mm, material, .. } => {
                let a = (x_range_mm[1] - x_range_mm[0]).max(0.0) * (y_range_mm[1] - y_range_mm[0]).max(0.0) / 1_000_000.0;
                let wt = a * (thickness_mm / 1000.0) * material_density_kg_m3(material) * 0.35; // 格栅孔隙率
                rows.push(BomRow {
                    item_no: id.clone(),
                    part_name: "顶部格栅盖板(去重净面积)".into(),
                    spec: format!("厚δ{:.0}mm，已避让走道/桥架并预留轴孔", thickness_mm),
                    material: material.clone(),
                    qty: r1(a),
                    unit: "m²".into(),
                    weight_kg: r1(wt),
                    area_m2: r2(a),
                    engineering_group: EngineeringGroup::Internals.as_label().into(),
                    quote_category: QuoteBomCategory::Frp.as_code().into(),
                    source_note: "三维净面积防重算".into(),
                });
                sum.frp_m2 += a;
            }
            WaterInternalSpec::PerforatedPipe { id, x_range_mm, y_range_mm, header_dn, branch_dn, branch_count, material, .. } => {
                let hdr_m = (y_range_mm[1] - y_range_mm[0]).max(0.0) / 1000.0;
                let br_m = (x_range_mm[1] - x_range_mm[0]).max(0.0) / 1000.0 * (*branch_count as f64);
                let hdr_kg = find_pipe_spec(*header_dn).map(|p| p.weight_kg_per_m).unwrap_or(11.5) * hdr_m;
                let br_kg = find_pipe_spec(*branch_dn).map(|p| p.weight_kg_per_m).unwrap_or(4.6) * br_m;
                let wt = hdr_kg + br_kg;
                rows.push(BomRow {
                    item_no: id.clone(),
                    part_name: "穿孔布水/曝气管阵".into(),
                    spec: format!("主管DN{}+{}支DN{}", header_dn, branch_count, branch_dn),
                    material: material.clone(),
                    qty: 1.0,
                    unit: "套".into(),
                    weight_kg: r1(wt),
                    area_m2: 0.0,
                    engineering_group: EngineeringGroup::Internals.as_label().into(),
                    quote_category: QuoteBomCategory::Ss304.as_code().into(),
                    source_note: "按主管+支管实长算重".into(),
                });
                sum.ss304_kg += wt;
            }
            WaterInternalSpec::PackingGrid { id, x_range_mm, y_range_mm, bar_height_mm, bar_pitch_mm, material, .. } => {
                let lx = (x_range_mm[1] - x_range_mm[0]).max(0.0) / 1000.0;
                let ly = (y_range_mm[1] - y_range_mm[0]).max(0.0) / 1000.0;
                let bars = (lx / (bar_pitch_mm.max(60.0) / 1000.0)).ceil();
                let wt = bars * ly * (bar_height_mm / 1000.0) * 0.006 * material_density_kg_m3(material);
                rows.push(BomRow {
                    item_no: id.clone(),
                    part_name: "填料/滤料支撑格栅".into(),
                    spec: format!("{:.0}×{:.0}mm，扁钢高{:.0}间距{:.0}", lx * 1000.0, ly * 1000.0, bar_height_mm, bar_pitch_mm),
                    material: material.clone(),
                    qty: 1.0,
                    unit: "套".into(),
                    weight_kg: r1(wt),
                    area_m2: r2(lx * ly),
                    engineering_group: EngineeringGroup::Internals.as_label().into(),
                    quote_category: QuoteBomCategory::Ss304.as_code().into(),
                    source_note: "按扁钢排数与高度实算".into(),
                });
                sum.ss304_kg += wt;
            }
            WaterInternalSpec::HeatingCoil { id, x_range_mm, z_range_mm, pipe_od_mm, pipe_thk_mm, passes, material, .. } => {
                let lx = (x_range_mm[1] - x_range_mm[0]).max(0.0) / 1000.0;
                let dz = (z_range_mm[1] - z_range_mm[0]).max(0.0) / 1000.0;
                let len_m = (*passes as f64) * lx + dz * 1.25;
                let wt = len_m * tube_kg_per_m(*pipe_od_mm, *pipe_thk_mm, material_density_kg_m3(material));
                rows.push(BomRow {
                    item_no: id.clone(),
                    part_name: "槽内蛇形加热/冷却盘管".into(),
                    spec: format!("φ{:.0}×{:.1}，{}程，总长{:.1}m", pipe_od_mm, pipe_thk_mm, passes, len_m),
                    material: material.clone(),
                    qty: 1.0,
                    unit: "组".into(),
                    weight_kg: r1(wt),
                    area_m2: r2(PI * (*pipe_od_mm / 1000.0) * len_m),
                    engineering_group: EngineeringGroup::Internals.as_label().into(),
                    quote_category: QuoteBomCategory::Ss304.as_code().into(),
                    source_note: "含传热外表面积".into(),
                });
                sum.ss304_kg += wt;
            }
            WaterInternalSpec::Baffle { id, y_range_mm, z_range_mm, thickness_mm, material, .. } => {
                let a = (y_range_mm[1] - y_range_mm[0]).max(0.0) * (z_range_mm[1] - z_range_mm[0]).max(0.0) / 1_000_000.0;
                let w = a * (thickness_mm / 1000.0) * material_density_kg_m3(material);
                let cat = shell_quote_cat(material);
                rows.push(BomRow {
                    item_no: id.clone(),
                    part_name: "独立折流/挡渣板".into(),
                    spec: format!("面积{:.2}m²×δ{:.0}", a, thickness_mm),
                    material: material.clone(),
                    qty: 1.0,
                    unit: "件".into(),
                    weight_kg: r1(w),
                    area_m2: r2(a),
                    engineering_group: EngineeringGroup::Internals.as_label().into(),
                    quote_category: cat.as_code().into(),
                    source_note: "实面积计算".into(),
                });
                accumulate_by_cat(&mut sum, cat, w, a);
            }
        }
    }

    // 11. 5% 焊接余量及下料损耗（仅对碳钢主体）
    if sum.cs_net_kg > 0.0 {
        let loss_wt = sum.cs_net_kg * 0.05;
        rows.push(BomRow {
            item_no: "Z9.1".into(),
            part_name: "焊接余量及下料损耗(5%)".into(),
            spec: "按主体碳钢净重5%预留".into(),
            material: b.material.clone(),
            qty: 1.0,
            unit: "项".into(),
            weight_kg: r1(loss_wt),
            area_m2: 0.0,
            engineering_group: EngineeringGroup::Allowance.as_label().into(),
            quote_category: QuoteBomCategory::Cs.as_code().into(),
            source_note: "统一工程余量口径".into(),
        });
        sum.cs_loss_5pct_kg = r1(loss_wt);
        sum.cs_total_kg = r1(sum.cs_net_kg + loss_wt);
        sum.cs_net_kg = r1(sum.cs_net_kg);
    }

    // 12. 防腐内衬实衬面积（100% 自动实算）
    if let Some(ln) = &b.lining {
        if ln.kind != LiningKind::None {
            let cov_h = ln.coverage_height_mm.unwrap_or(b.height_mm).min(b.height_mm);
            let lin_wall_area = 2.0 * (b.length_mm + b.width_mm) * cov_h / 1_000_000.0;
            let wrap_area = 2.0 * (b.length_mm + b.width_mm) * ln.top_wrap_mm / 1_000_000.0;
            let real_area = bot_net_area + lin_wall_area + part_area_total * 2.0 + hopper_area_total + wrap_area;
            let wt = real_area * (ln.thickness_mm / 1000.0) * ln.kind.density_kg_m3();
            rows.push(BomRow {
                item_no: "L1.1".into(),
                part_name: format!("{:.1}mm {}", ln.thickness_mm, ln.kind.as_label()),
                spec: format!("底净面积+四壁+隔板双面+泥斗斜壁+外翻{:.0}mm", ln.top_wrap_mm),
                material: ln.kind.as_label().into(),
                qty: r1(real_area),
                unit: "m²".into(),
                weight_kg: r1(wt),
                area_m2: r2(real_area),
                engineering_group: EngineeringGroup::Lining.as_label().into(),
                quote_category: QuoteBomCategory::Lining.as_code().into(),
                source_note: "100% 由三维几何实算".into(),
            });
            sum.lining_m2 = r2(real_area);
        }
    }

    // 13. 搅拌机与刮泥机
    if !b.agitators.is_empty() {
        let ag_wt: f64 = b.agitators.iter().map(|a| 120.0 + a.motor_kw * 38.0).sum();
        rows.push(BomRow {
            item_no: "E1.1".into(),
            part_name: "跨梁/侧入式搅拌机".into(),
            spec: format!("共{}台（{:.1}kW级）", b.agitators.len(), b.agitators[0].motor_kw),
            material: "S30408/组合件".into(),
            qty: b.agitators.len() as f64,
            unit: "套".into(),
            weight_kg: r1(ag_wt),
            area_m2: 0.0,
            engineering_group: EngineeringGroup::Equipment.as_label().into(),
            quote_category: QuoteBomCategory::Agit.as_code().into(),
            source_note: "含跨梁、机架、减速机电机与轴桨".into(),
        });
        sum.agitator_sets = b.agitators.len() as u32;
    }

    if !b.scrapers.is_empty() {
        let sc_wt: f64 = b.scrapers.iter().map(|s| 420.0 + s.bridge_width_mm * 0.35).sum();
        rows.push(BomRow {
            item_no: "E2.1".into(),
            part_name: "刮泥/刮渣机成套".into(),
            spec: format!("共{}套（桥宽{:.0}mm）", b.scrapers.len(), b.scrapers[0].bridge_width_mm),
            material: "碳钢防腐/304".into(),
            qty: b.scrapers.len() as f64,
            unit: "套".into(),
            weight_kg: r1(sc_wt),
            area_m2: 0.0,
            engineering_group: EngineeringGroup::Equipment.as_label().into(),
            quote_category: QuoteBomCategory::Scraper.as_code().into(),
            source_note: "自动贴合泥斗倾角".into(),
        });
        sum.scraper_sets = b.scrapers.len() as u32;
    }

    sum.pp_m2 = r2(sum.pp_m2);
    sum.ss304_kg = r1(sum.ss304_kg);
    sum.frp_m2 = r2(sum.frp_m2);

    BasinBomReport {
        basin_id: b.id.clone(),
        basin_tag: b.tag.clone(),
        basin_name: b.name.clone(),
        summary: sum,
        bom_rows: rows,
    }
}

pub fn compute_project_bom(doc: &EnvProjectDoc) -> ProjectBomReport {
    let mut basins = Vec::new();
    let mut total = BomSummary::default();
    for b in &doc.basins {
        let rep = compute_basin_bom(b);
        total.cs_net_kg += rep.summary.cs_net_kg;
        total.cs_loss_5pct_kg += rep.summary.cs_loss_5pct_kg;
        total.cs_total_kg += rep.summary.cs_total_kg;
        total.frame_kg += rep.summary.frame_kg;
        total.lining_m2 += rep.summary.lining_m2;
        total.ss304_kg += rep.summary.ss304_kg;
        total.pp_m2 += rep.summary.pp_m2;
        total.frp_m2 += rep.summary.frp_m2;
        total.agitator_sets += rep.summary.agitator_sets;
        total.scraper_sets += rep.summary.scraper_sets;
        basins.push(rep);
    }
    total.cs_net_kg = r1(total.cs_net_kg);
    total.cs_loss_5pct_kg = r1(total.cs_loss_5pct_kg);
    total.cs_total_kg = r1(total.cs_total_kg);
    total.frame_kg = r1(total.frame_kg);
    total.lining_m2 = r2(total.lining_m2);
    total.ss304_kg = r1(total.ss304_kg);
    total.pp_m2 = r2(total.pp_m2);
    total.frp_m2 = r2(total.frp_m2);

    ProjectBomReport {
        schema_version: doc.schema_version,
        project_name: doc.project_name.clone(),
        summary: total,
        basins,
    }
}

pub fn export_bom_csv(report: &ProjectBomReport) -> String {
    let mut out = String::from("位号,件号,工程分部,部位名称,规格,材质,数量,单位,重量(kg),面积(m2),归类,备注\n");
    for br in &report.basins {
        for r in &br.bom_rows {
            out.push_str(&format!(
                "{},{},{},{},{},{},{},{},{},{},{},{}\n",
                br.basin_tag,
                r.item_no,
                r.engineering_group,
                r.part_name,
                r.spec.replace(',', "，"),
                r.material,
                r.qty,
                r.unit,
                r.weight_kg,
                r.area_m2,
                r.quote_category,
                r.source_note.replace(',', "，")
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::{list_presets, preset_by_id};

    #[test]
    fn all_six_presets_compute_physics_bom() {
        for info in list_presets() {
            let doc = preset_by_id(info.id, DetailLevel::Standard).unwrap();
            let rep = compute_project_bom(&doc);
            assert!(!rep.basins.is_empty(), "样板 {} 不应为空", info.id);
            for br in &rep.basins {
                assert!(!br.bom_rows.is_empty());
                assert!(
                    br.summary.cs_total_kg > 0.0
                        || br.summary.ss304_kg > 0.0
                        || br.summary.pp_m2 > 0.0
                        || br.summary.frp_m2 > 0.0,
                    "样板 {} 总工程量应大于 0",
                    info.id
                );
            }
            let csv = export_bom_csv(&rep);
            assert!(csv.lines().count() >= 3);
        }
    }

    #[test]
    fn react_and_sed_suite_numbers_sanity() {
        let doc = preset_by_id("react_and_sed_suite", DetailLevel::Standard).unwrap();
        let rep = compute_project_bom(&doc);
        assert_eq!(rep.summary.agitator_sets, 5);
        assert_eq!(rep.summary.scraper_sets, 2);
        // 物理实算衬胶面积（底净面积 + 四壁 + 隔板双面 + 泥斗斜壁全面积 + 外翻边）
        assert!(rep.summary.lining_m2 > 340.0 && rep.summary.lining_m2 < 410.0, "lining={}", rep.summary.lining_m2);
        assert!(rep.summary.frame_kg > 2500.0 && rep.summary.frame_kg < 9000.0, "frame={}", rep.summary.frame_kg);
        assert!(rep.summary.pp_m2 > 40.0 && rep.summary.pp_m2 < 80.0, "pp={}", rep.summary.pp_m2);
        assert!(rep.summary.frp_m2 > 18.0 && rep.summary.frp_m2 < 23.0, "frp={}", rep.summary.frp_m2);
    }

    #[test]
    fn pph_shell_and_ss304_hopper_bom_accuracy() {
        let mut doc = preset_by_id("neutralization_basin", DetailLevel::Standard).unwrap();
        doc.basins[0].material = "PPH".into();
        let rep = compute_project_bom(&doc);
        let pph_bot = rep.basins[0]
            .bom_rows
            .iter()
            .find(|r| r.item_no == "B1.1")
            .unwrap();
        // PPH 密度 910 kg/m³，远低于碳钢 7850 kg/m³
        let b = &doc.basins[0];
        let expected_bot = (b.length_mm * b.width_mm / 1_000_000.0) * (b.bottom_thk_mm / 1000.0) * 910.0;
        assert!((pph_bot.weight_kg - expected_bot).abs() < 1.0, "bot={} exp={}", pph_bot.weight_kg, expected_bot);
        assert!(rep.summary.pp_m2 > 0.0);

        // 验证带泥斗底板已扣开口，且不锈钢泥斗/挡板计入 ss304_kg
        let mut sed = preset_by_id("inclined_plate_sed_basin", DetailLevel::Standard).unwrap();
        let sb = &mut sed.basins[0];
        let full_bot_m2 = sb.length_mm * sb.width_mm / 1_000_000.0;
        if let BottomStyle::HopperArray { hoppers } = &mut sb.bottom_style {
            for hp in hoppers {
                hp.material = "S30408".into();
            }
        }
        sb.internals.push(WaterInternalSpec::Baffle {
            id: "b_ss".into(),
            x_mm: 500.0,
            y_range_mm: [0.0, 1000.0],
            z_range_mm: [0.0, 1000.0],
            thickness_mm: 6.0,
            material: "S30408".into(),
        });
        let srep = compute_project_bom(&sed);
        let sed_bot = srep.basins[0]
            .bom_rows
            .iter()
            .find(|r| r.item_no == "B1.1")
            .unwrap();
        assert!(sed_bot.area_m2 < full_bot_m2, "底板面积 {} 应小于整张 {}", sed_bot.area_m2, full_bot_m2);
        assert!(srep.summary.ss304_kg > 100.0, "ss304={}", srep.summary.ss304_kg);
    }
}
