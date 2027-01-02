//! 7 类通用环保与化工箱槽内件建模器。
//!
//! 1. 斜板/斜管沉淀模块（自动避让中心稳流筒）
//! 2. 304 U 型三角形锯齿堰口集水槽
//! 3. 顶部 FRP / 钢格栅盖板（按穿轴坐标自动布尔开圆孔）
//! 4. 穿孔布水管 / 曝气管阵
//! 5. 填料 / 滤料支撑格栅
//! 6. 槽内蛇形加热 / 冷却盘管
//! 7. 独立折流 / 挡渣板

use crate::cad::{
    box_corner, cut_cylinder, cylinder, hollow_tube, paint_opaque, paint_translucent,
    rotated_plate, Palette,
};
use crate::craft::plugin::types::PluginError;
use env_schema::{BasinSpec, WaterInternalSpec};

pub fn build_internals(b: &BasinSpec) -> Result<(), PluginError> {
    let [ox, oy, oz] = b.origin_mm;
    let z_top = oz + b.height_mm;

    for it in &b.internals {
        match it {
            WaterInternalSpec::InclinedPlate {
                id,
                x_range_mm,
                y_range_mm,
                z_bottom_mm,
                plate_height_mm,
                angle_deg,
                pitch_mm,
                avoid_center_xy_mm,
                avoid_radius_mm,
                ..
            } => {
                // 左右两侧托梁（固定在池内壁）
                let z_sup = oz + z_bottom_mm - 60.0;
                let lx = (x_range_mm[1] - x_range_mm[0]).max(100.0);
                let l_y = (y_range_mm[1] - y_range_mm[0]).max(100.0);
                let tl1 = format!("{}_{}_托梁前", b.tag, id);
                let tl2 = format!("{}_{}_托梁后", b.tag, id);
                box_corner(&tl1, [ox + x_range_mm[0], oy + y_range_mm[0], z_sup], lx, 60.0, 60.0)?;
                box_corner(&tl2, [ox + x_range_mm[0], oy + y_range_mm[1] - 60.0, z_sup], lx, 60.0, 60.0)?;
                paint_opaque(&[&tl1, &tl2], Palette::STEEL_DARK, 0.72, 0.44);

                let z_mid = oz + z_bottom_mm + plate_height_mm * 0.5;
                let slant = (plate_height_mm / angle_deg.to_radians().sin().max(0.3)).max(300.0);
                let tilt = 90.0 - angle_deg;
                let mut x = x_range_mm[0] + pitch_mm * 0.5;
                let mut idx = 0usize;
                let mut plates = Vec::new();
                while x < x_range_mm[1] - pitch_mm * 0.3 {
                    idx += 1;
                    // 若避让中心稳流筒，拆为前/后两段
                    let hit_avoid = avoid_center_xy_mm
                        .is_some_and(|ac| (x - ac[0]).abs() < *avoid_radius_mm);
                    if let (true, Some(ac)) = (hit_avoid, avoid_center_xy_mm) {
                        let y_front_end = (ac[1] - avoid_radius_mm).max(y_range_mm[0]);
                        let y_back_start = (ac[1] + avoid_radius_mm).min(y_range_mm[1]);
                        if y_front_end - y_range_mm[0] > 80.0 {
                            let sy = y_front_end - y_range_mm[0];
                            let pn = format!("{}_{}_斜板{}前", b.tag, id, idx);
                            rotated_plate(&pn, [ox + x, oy + y_range_mm[0] + sy * 0.5, z_mid], [8.0, sy, slant], [0.0, 1.0, 0.0], tilt)?;
                            plates.push(pn);
                        }
                        if y_range_mm[1] - y_back_start > 80.0 {
                            let sy = y_range_mm[1] - y_back_start;
                            let pn = format!("{}_{}_斜板{}后", b.tag, id, idx);
                            rotated_plate(&pn, [ox + x, oy + y_back_start + sy * 0.5, z_mid], [8.0, sy, slant], [0.0, 1.0, 0.0], tilt)?;
                            plates.push(pn);
                        }
                    } else {
                        let pn = format!("{}_{}_斜板{}", b.tag, id, idx);
                        rotated_plate(&pn, [ox + x, oy + y_range_mm[0] + l_y * 0.5, z_mid], [8.0, l_y, slant], [0.0, 1.0, 0.0], tilt)?;
                        plates.push(pn);
                    }
                    x += pitch_mm.max(100.0);
                }
                let refs: Vec<&str> = plates.iter().map(String::as_str).collect();
                paint_translucent(&refs, Palette::PP_BLUE, 0.58);
            }

            WaterInternalSpec::WeirTrough {
                id,
                x_range_mm,
                y_centers_mm,
                width_mm,
                depth_mm,
                z_top_mm,
                notch_pitch_mm,
                wall_thk_mm,
                ..
            } => {
                let lx = (x_range_mm[1] - x_range_mm[0]).max(200.0);
                let zt = oz + z_top_mm;
                let zb = zt - depth_mm;
                let wt = wall_thk_mm.max(4.0);
                let mut parts = Vec::new();
                for (ti, &yc) in y_centers_mm.iter().enumerate() {
                    let k = ti + 1;
                    let cy = oy + yc;
                    let b_n = format!("{}_{}_槽{}底", b.tag, id, k);
                    let w1_n = format!("{}_{}_槽{}壁A", b.tag, id, k);
                    let w2_n = format!("{}_{}_槽{}壁B", b.tag, id, k);
                    box_corner(&b_n, [ox + x_range_mm[0], cy - width_mm * 0.5, zb], lx, *width_mm, wt)?;
                    box_corner(&w1_n, [ox + x_range_mm[0], cy - width_mm * 0.5, zb], lx, wt, *depth_mm)?;
                    box_corner(&w2_n, [ox + x_range_mm[0], cy + width_mm * 0.5 - wt, zb], lx, wt, *depth_mm)?;
                    parts.extend([b_n, w1_n, w2_n]);

                    // 45° 旋转三角形锯齿堰口切割（每边均匀切出）
                    let n_notch = ((lx - 300.0) / notch_pitch_mm.max(200.0)).floor().max(0.0) as usize;
                    for ni in 0..=n_notch {
                        let nx = ox + x_range_mm[0] + 180.0 + (ni as f64) * notch_pitch_mm.max(200.0);
                        if nx > ox + x_range_mm[1] - 120.0 {
                            break;
                        }
                        let notch_c = [nx, cy, zt];
                        let tmp_name = format!("__tmp_notch_{k}_{ni}");
                        crate::store::cmd(
                            "solid.box",
                            serde_json::json!({
                                "center": notch_c,
                                "length": 60.0,
                                "width": width_mm + 24.0,
                                "height": 60.0,
                                "operation": "new_body",
                                "body_name": tmp_name
                            }),
                        )?;
                        let cut_step = (|| -> Result<(), PluginError> {
                            crate::store::cmd(
                                "solid.move",
                                serde_json::json!({
                                    "bodies": [tmp_name],
                                    "origin": notch_c,
                                    "axis": [0.0, 1.0, 0.0],
                                    "angle": "45 deg"
                                }),
                            )?;
                            crate::store::cmd(
                                "solid.combine",
                                serde_json::json!({
                                    "target": format!("{}_{}_槽{}壁A", b.tag, id, k),
                                    "tools": [tmp_name],
                                    "operation": "cut",
                                    "keep_tools": true
                                }),
                            )?;
                            crate::store::cmd(
                                "solid.combine",
                                serde_json::json!({
                                    "target": format!("{}_{}_槽{}壁B", b.tag, id, k),
                                    "tools": [tmp_name],
                                    "operation": "cut",
                                    "keep_tools": false
                                }),
                            )?;
                            Ok(())
                        })();
                        if let Err(err) = cut_step {
                            let _ = crate::store::cmd(
                                "selection.delete",
                                serde_json::json!({ "bodies": [tmp_name] }),
                            );
                            return Err(err);
                        }
                    }
                }
                let refs: Vec<&str> = parts.iter().map(String::as_str).collect();
                paint_opaque(&refs, Palette::SS304, 0.85, 0.28);
            }

            WaterInternalSpec::FrpGrating {
                id,
                x_range_mm,
                y_range_mm,
                thickness_mm,
                shaft_holes,
                panels,
                ..
            } => {
                let np = (*panels).max(1) as usize;
                let total_x = (x_range_mm[1] - x_range_mm[0]).max(100.0);
                let total_y = (y_range_mm[1] - y_range_mm[0]).max(100.0);
                let gap = 20.0;
                let pw = (total_x - gap * ((np - 1) as f64)) / (np as f64);
                let z0 = z_top - thickness_mm;
                let mut names = Vec::new();
                for pi in 0..np {
                    let px = ox + x_range_mm[0] + (pi as f64) * (pw + gap);
                    let pn = format!("{}_{}_格栅{}", b.tag, id, pi + 1);
                    box_corner(&pn, [px, oy + y_range_mm[0], z0], pw, total_y, *thickness_mm)?;
                    // 检查穿轴圆孔是否落在本块盖板内并执行布尔真通孔
                    for [hx, hy, hd] in shaft_holes {
                        let wx = ox + *hx;
                        let wy = oy + *hy;
                        if wx > px && wx < px + pw && wy > oy + y_range_mm[0] && wy < oy + y_range_mm[1] {
                            cut_cylinder([wx, wy, z0 - 10.0], "Z", *hd, *thickness_mm + 20.0, &[&pn])?;
                        }
                    }
                    names.push(pn);
                }
                let refs: Vec<&str> = names.iter().map(String::as_str).collect();
                paint_translucent(&refs, Palette::FRP_GREEN, 0.52);
            }

            WaterInternalSpec::PerforatedPipe {
                id,
                x_range_mm,
                y_range_mm,
                z_mm,
                header_dn,
                branch_dn,
                branch_count,
                ..
            } => {
                let hdr_od = pv_standards::find_pipe_spec(*header_dn).map(|p| p.od_mm).unwrap_or(108.0);
                let br_od = pv_standards::find_pipe_spec(*branch_dn).map(|p| p.od_mm).unwrap_or(57.0);
                let zp = oz + z_mm;
                let ly = (y_range_mm[1] - y_range_mm[0]).max(100.0);
                let lx = (x_range_mm[1] - x_range_mm[0]).max(100.0);
                let hn = format!("{}_{}_主管", b.tag, id);
                hollow_tube(&hn, [ox + x_range_mm[0], oy + y_range_mm[0], zp], "Y", hdr_od, hdr_od - 8.0, ly)?;
                let mut names = vec![hn];
                let bc = (*branch_count).max(1) as usize;
                for bi in 0..bc {
                    let y = oy + y_range_mm[0] + ly * ((bi as f64 + 0.5) / bc as f64);
                    let bn = format!("{}_{}_支管{}", b.tag, id, bi + 1);
                    cylinder(&bn, [ox + x_range_mm[0], y, zp], "X", br_od, lx)?;
                    names.push(bn);
                }
                let refs: Vec<&str> = names.iter().map(String::as_str).collect();
                paint_opaque(&refs, Palette::SS304, 0.85, 0.30);
            }

            WaterInternalSpec::PackingGrid {
                id,
                x_range_mm,
                y_range_mm,
                z_mm,
                bar_height_mm,
                bar_pitch_mm,
                ..
            } => {
                let lx = (x_range_mm[1] - x_range_mm[0]).max(100.0);
                let ly = (y_range_mm[1] - y_range_mm[0]).max(100.0);
                let zp = oz + z_mm;
                let pitch = bar_pitch_mm.max(120.0);
                let count = (lx / pitch).floor().max(2.0) as usize;
                let mut names = Vec::new();
                for i in 0..=count {
                    let x = ox + x_range_mm[0] + (lx * i as f64) / count as f64 - 4.0;
                    let bn = format!("{}_{}_格栅条{}", b.tag, id, i + 1);
                    box_corner(&bn, [x, oy + y_range_mm[0], zp], 8.0, ly, *bar_height_mm)?;
                    names.push(bn);
                }
                let refs: Vec<&str> = names.iter().map(String::as_str).collect();
                paint_opaque(&refs, Palette::SS304, 0.84, 0.32);
            }

            WaterInternalSpec::HeatingCoil {
                id,
                x_range_mm,
                y_mm,
                z_range_mm,
                pipe_od_mm,
                passes,
                ..
            } => {
                let lx = (x_range_mm[1] - x_range_mm[0]).max(200.0);
                let np = (*passes).clamp(2, 12) as usize;
                let dz = (z_range_mm[1] - z_range_mm[0]).max(150.0) / (np - 1) as f64;
                let mut names = Vec::new();
                for pi in 0..np {
                    let z = oz + z_range_mm[0] + (pi as f64) * dz;
                    let pn = format!("{}_{}_盘管{}", b.tag, id, pi + 1);
                    cylinder(&pn, [ox + x_range_mm[0], oy + y_mm, z], "X", *pipe_od_mm, lx)?;
                    names.push(pn);
                    if pi + 1 < np {
                        let rx = if pi % 2 == 0 { ox + x_range_mm[1] } else { ox + x_range_mm[0] };
                        let cn = format!("{}_{}_弯连接{}", b.tag, id, pi + 1);
                        cylinder(&cn, [rx, oy + y_mm, z], "Z", *pipe_od_mm, dz)?;
                        names.push(cn);
                    }
                }
                let refs: Vec<&str> = names.iter().map(String::as_str).collect();
                paint_opaque(&refs, Palette::SS304, 0.90, 0.22);
            }

            WaterInternalSpec::Baffle {
                id,
                x_mm,
                y_range_mm,
                z_range_mm,
                thickness_mm,
                ..
            } => {
                let bn = format!("{}_{}_挡板", b.tag, id);
                box_corner(
                    &bn,
                    [ox + x_mm - thickness_mm * 0.5, oy + y_range_mm[0], oz + z_range_mm[0]],
                    *thickness_mm,
                    (y_range_mm[1] - y_range_mm[0]).max(50.0),
                    (z_range_mm[1] - z_range_mm[0]).max(50.0),
                )?;
                paint_opaque(&[&bn], Palette::SHELL_CS, 0.60, 0.45);
            }
        }
    }
    Ok(())
}
