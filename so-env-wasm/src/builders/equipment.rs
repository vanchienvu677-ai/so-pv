//! 动设备建模器：顶插跨梁/侧入式搅拌机 + 中心传动/行车式刮泥机。

use crate::cad::{
    box_center, box_corner, channel_beam, cylinder, hollow_tube, oriented_strut, paint_opaque,
    rotated_plate, Palette,
};
use crate::craft::plugin::types::PluginError;
use env_schema::{AgitatorMount, BasinSpec, ImpellerKind, ScraperKind};
use pv_standards::find_structural_steel;

/// 构造全部搅拌装置（支持跨梁多台偏心阵列与侧入式安装）。
pub fn build_agitators(b: &BasinSpec) -> Result<(), PluginError> {
    let [ox, oy, oz] = b.origin_mm;
    let z_top = oz + b.height_mm;

    for (i, ag) in b.agitators.iter().enumerate() {
        let p = format!("{}_搅拌{}", b.tag, i + 1);
        let cx = ox + ag.center_xy_mm[0];
        let cy = oy + ag.center_xy_mm[1];

        if ag.mount == AgitatorMount::SideEntry {
            let sz = oz + ag.side_z_mm.unwrap_or(900.0);
            let face = ag.side_face.as_deref().unwrap_or("-X");
            let (axis, bx, by, dir) = match face {
                "+X" => ("X", ox + b.length_mm, cy, 1.0),
                "-Y" => ("Y", cx, oy, -1.0),
                "+Y" => ("Y", cx, oy + b.width_mm, 1.0),
                _ => ("X", ox, cy, -1.0),
            };
            let flange_base = if axis == "X" { [bx + if dir < 0.0 { -25.0 } else { 0.0 }, by, sz] } else { [bx, by + if dir < 0.0 { -25.0 } else { 0.0 }, sz] };
            let motor_base = if axis == "X" { [bx + if dir < 0.0 { -480.0 } else { 140.0 }, by, sz] } else { [bx, by + if dir < 0.0 { -480.0 } else { 140.0 }, sz] };
            let shaft_base = if axis == "X" { [bx + if dir < 0.0 { 0.0 } else { -700.0 }, by, sz] } else { [bx, by + if dir < 0.0 { 0.0 } else { -700.0 }, sz] };
            let fn_n = format!("{p}_侧法");
            let mn_n = format!("{p}_电机");
            let sh_n = format!("{p}_304轴");
            cylinder(&fn_n, flange_base, axis, 280.0, 25.0)?;
            cylinder(&mn_n, motor_base, axis, 230.0, 340.0)?;
            cylinder(&sh_n, shaft_base, axis, ag.shaft_od_mm.min(60.0), 700.0)?;
            paint_opaque(&[&fn_n, &mn_n], Palette::MOTOR_BLUE, 0.65, 0.35);
            paint_opaque(&[&sh_n], Palette::SS304, 0.88, 0.25);
            continue;
        }

        // 顶插跨梁式：双槽钢跨梁
        let bs = find_structural_steel(&ag.beam_steel);
        let bh = bs.map(|s| s.height_h_mm).unwrap_or(126.0);
        let bb = bs.map(|s| s.width_b_mm).unwrap_or(53.0);
        let btw = bs.map(|s| s.web_thk_d_mm).unwrap_or(5.5);
        let btf = bs.map(|s| s.flange_thk_t_mm).unwrap_or(9.0);
        let span = (ag.beam_span_mm[1] - ag.beam_span_mm[0]).max(600.0);
        let off = 140.0;

        if ag.beam_axis.eq_ignore_ascii_case("X") {
            let sx = ox + ag.beam_span_mm[0];
            channel_beam(&format!("{p}_梁A"), [sx, cy - off - bb * 0.5, z_top], span, "X", bh, bb, btw, btf, Palette::STEEL_DARK)?;
            channel_beam(&format!("{p}_梁B"), [sx, cy + off - bb * 0.5, z_top], span, "X", bh, bb, btw, btf, Palette::STEEL_DARK)?;
        } else {
            let sy = oy + ag.beam_span_mm[0];
            channel_beam(&format!("{p}_梁A"), [cx - off - bb * 0.5, sy, z_top], span, "Y", bh, bb, btw, btf, Palette::STEEL_DARK)?;
            channel_beam(&format!("{p}_梁B"), [cx + off - bb * 0.5, sy, z_top], span, "Y", bh, bb, btw, btf, Palette::STEEL_DARK)?;
        }

        let z_base = z_top + bh;
        let plate_n = format!("{p}_304底盖");
        let stand_n = format!("{p}_机架");
        let cpl_n = format!("{p}_联轴器");
        let red_n = format!("{p}_减速机");
        let mot_n = format!("{p}_电机");
        let jbox_n = format!("{p}_接线盒");
        let sh_n = format!("{p}_304主轴");

        box_center(&plate_n, [cx, cy, z_base + 12.5], 440.0, 440.0, 25.0)?;
        cylinder(&stand_n, [cx, cy, z_base + 25.0], "Z", 260.0, 420.0)?;
        cylinder(&cpl_n, [cx, cy, z_base + 445.0], "Z", 180.0, 90.0)?;
        cylinder(&red_n, [cx, cy, z_base + 535.0], "Z", 360.0, 320.0)?;
        cylinder(&mot_n, [cx, cy, z_base + 855.0], "Z", 260.0, 380.0)?;
        box_center(&jbox_n, [cx + 155.0, cy, z_base + 1045.0], 110.0, 110.0, 120.0)?;

        let shaft_bot = oz + ag.bottom_clearance_mm;
        let shaft_len = (z_base + 25.0 - shaft_bot).max(600.0);
        cylinder(&sh_n, [cx, cy, shaft_bot], "Z", ag.shaft_od_mm, shaft_len)?;

        paint_opaque(&[&plate_n, &sh_n], Palette::SS304, 0.88, 0.25);
        paint_opaque(&[&stand_n], Palette::STEEL_DARK, 0.72, 0.42);
        paint_opaque(&[&cpl_n], Palette::STEEL_GRAY, 0.80, 0.35);
        paint_opaque(&[&red_n, &mot_n, &jbox_n], Palette::MOTOR_BLUE, 0.62, 0.36);

        // 多层桨叶（支持 45° 折叶/涡轮/推进/锚式）
        let stages = ag.impeller_stages.clamp(1, 4);
        let z_first = shaft_bot + 160.0;
        let step_z = if stages > 1 {
            ((b.height_mm - ag.bottom_clearance_mm - 800.0).max(500.0)) / (stages - 1) as f64
        } else {
            0.0
        };
        let blade_r = ag.impeller_od_mm * 0.5;
        for st in 0..stages {
            let zp = z_first + (st as f64) * step_z;
            let hub_n = format!("{p}_轮毂{}", st + 1);
            cylinder(&hub_n, [cx, cy, zp - 45.0], "Z", ag.shaft_od_mm + 60.0, 90.0)?;
            paint_opaque(&[&hub_n], Palette::SS304, 0.88, 0.25);

            match ag.impeller {
                ImpellerKind::Anchor => {
                    let b1 = format!("{p}_锚臂{}", st + 1);
                    box_center(&b1, [cx, cy, zp], ag.impeller_od_mm, 24.0, 120.0)?;
                    paint_opaque(&[&b1], Palette::SS304, 0.88, 0.25);
                }
                _ => {
                    let n_blades = if ag.impeller == ImpellerKind::Turbine { 4 } else { 2 };
                    let pitch_deg = match ag.impeller {
                        ImpellerKind::PitchedBlade => 45.0,
                        ImpellerKind::Propeller => 32.0,
                        _ => 0.0,
                    };
                    for bi in 0..n_blades {
                        let yaw = (bi as f64) * (360.0 / n_blades as f64);
                        let yaw_rad = yaw.to_radians();
                        let len = (blade_r - ag.shaft_od_mm * 0.5).max(160.0);
                        let r_mid = ag.shaft_od_mm * 0.5 + len * 0.5;
                        let bc = [cx + r_mid * yaw_rad.cos(), cy + r_mid * yaw_rad.sin(), zp];
                        let bn = format!("{p}_桨{}_{}", st + 1, bi + 1);
                        rotated_plate(&bn, bc, [len, 14.0, 180.0], [1.0, 0.0, 0.0], pitch_deg)?;
                        if yaw.abs() > 0.1 {
                            let _ = crate::store::cmd(
                                "solid.move",
                                serde_json::json!({
                                    "bodies": [bn],
                                    "origin": bc,
                                    "axis": [0.0, 0.0, 1.0],
                                    "angle": format!("{yaw:.3} deg")
                                }),
                            );
                        }
                        paint_opaque(&[&bn], Palette::SS304, 0.88, 0.25);
                    }
                }
            }
        }
    }
    Ok(())
}

/// 构造刮泥/刮渣机（中心传动型自动贴合泥斗倾角并留安全运行间隙；行车式跨池桁架）。
pub fn build_scrapers(b: &BasinSpec) -> Result<(), PluginError> {
    let [ox, oy, oz] = b.origin_mm;
    let z_top = oz + b.height_mm;

    for (i, sc) in b.scrapers.iter().enumerate() {
        let p = format!("{}_刮泥机{}", b.tag, i + 1);
        let cx = ox + sc.center_xy_mm[0];
        let cy = oy + sc.center_xy_mm[1];

        let bs = find_structural_steel(&sc.bridge_steel);
        let bh = bs.map(|s| s.height_h_mm).unwrap_or(160.0);
        let bb = bs.map(|s| s.width_b_mm).unwrap_or(63.0);
        let btw = bs.map(|s| s.web_thk_d_mm).unwrap_or(6.5);
        let btf = bs.map(|s| s.flange_thk_t_mm).unwrap_or(10.0);

        let bw = sc.bridge_width_mm;
        let bridge_len = b.width_mm + 120.0;
        let y0 = oy - 60.0;
        channel_beam(&format!("{p}_桥梁A"), [cx - bw * 0.5, y0, z_top], bridge_len, "Y", bh, bb, btw, btf, Palette::STEEL_DARK)?;
        channel_beam(&format!("{p}_桥梁B"), [cx + bw * 0.5 - bb, y0, z_top], bridge_len, "Y", bh, bb, btw, btf, Palette::STEEL_DARK)?;

        let deck_n = format!("{p}_桥面走道");
        box_corner(&deck_n, [cx - bw * 0.5, y0, z_top + bh], bw, bridge_len, 10.0)?;
        paint_opaque(&[&deck_n], Palette::STEEL_GRAY, 0.55, 0.55);

        if sc.kind == ScraperKind::BridgeTraveling {
            let bl_n = format!("{p}_水下刮板");
            box_center(&bl_n, [cx, oy + b.width_mm * 0.5, oz + 80.0], 24.0, b.width_mm - 120.0, 140.0)?;
            paint_opaque(&[&bl_n], Palette::SCRAPER_ORANGE, 0.45, 0.55);
            continue;
        }

        // 中心传动驱动头（回转支承 + 行星减速箱 + 电机 + 红色过扭仪表盒）
        let zd = z_top + bh + 10.0;
        let slew_n = format!("{p}_回转支承座");
        let gb_n = format!("{p}_行星减速箱");
        let dm_n = format!("{p}_驱动电机");
        let box_n = format!("{p}_过扭仪表盒");
        cylinder(&slew_n, [cx, cy, zd], "Z", 620.0, 75.0)?;
        cylinder(&gb_n, [cx, cy, zd + 75.0], "Z", 400.0, 260.0)?;
        cylinder(&dm_n, [cx, cy, zd + 335.0], "Z", 260.0, 320.0)?;
        box_center(&box_n, [cx + 260.0, cy, zd + 180.0], 140.0, 160.0, 200.0)?;
        paint_opaque(&[&slew_n], Palette::SCRAPER_ORANGE, 0.5, 0.45);
        paint_opaque(&[&gb_n, &dm_n], Palette::MOTOR_BLUE, 0.65, 0.35);
        paint_opaque(&[&box_n], Palette::ALARM_RED, 0.35, 0.45);

        // 根据关联泥斗动态确定主轴底标高与双臂斜刮桁架（留安全间隙，零穿模）
        let hopper_opt = sc
            .hopper_id
            .as_deref()
            .and_then(|hid| b.hoppers().iter().find(|h| h.id == hid))
            .or_else(|| b.hoppers().first());

        let (z_shaft_bot, r_lo, z_lo, r_hi, z_hi) = if let Some(hp) = hopper_opt {
            let hz_bot = oz + hp.bot_z_offset_mm;
            let gap = sc.hopper_clearance_mm.max(25.0);
            let r_bot_in = (hp.bot_size_mm[0] * 0.5 - hp.thk_mm - gap).max(160.0);
            let r_top_in = (hp.top_size_mm[0] * 0.5 - hp.thk_mm - gap - 150.0).max(r_bot_in + 200.0);
            let z_lo_s = hz_bot + 110.0;
            let z_hi_s = hz_bot + hp.depth_mm - 160.0;
            (hz_bot + 50.0, r_bot_in, z_lo_s, r_top_in, z_hi_s)
        } else {
            (oz + 50.0, 200.0, oz + 120.0, 1200.0, oz + 120.0)
        };

        let sh_n = format!("{p}_传动主轴");
        cylinder(&sh_n, [cx, cy, z_shaft_bot], "Z", sc.shaft_od_mm, zd - z_shaft_bot)?;
        paint_opaque(&[&sh_n], Palette::SS304, 0.85, 0.28);

        let cyl_n = format!("{p}_稳流保护筒");
        let cy_zb = oz + sc.baffle_cyl_z_mm[0];
        let cy_h = (sc.baffle_cyl_z_mm[1] - sc.baffle_cyl_z_mm[0]).max(300.0);
        hollow_tube(&cyl_n, [cx, cy, cy_zb], "Z", sc.baffle_cyl_od_mm, sc.baffle_cyl_od_mm - 12.0, cy_h)?;
        paint_opaque(&[&cyl_n], Palette::SS304, 0.80, 0.35);

        let hu_n = format!("{p}_上轮毂");
        let hl_n = format!("{p}_下轮毂");
        cylinder(&hu_n, [cx, cy, z_hi - 45.0], "Z", sc.shaft_od_mm + 70.0, 90.0)?;
        cylinder(&hl_n, [cx, cy, z_lo - 45.0], "Z", sc.shaft_od_mm + 70.0, 90.0)?;
        paint_opaque(&[&hu_n, &hl_n], Palette::SS304, 0.85, 0.30);

        for (ai, dir) in [1.0, -1.0].iter().enumerate() {
            let k = ai + 1;
            let arm_n = format!("{p}_斜刮臂_{k}");
            let bl_n = format!("{p}_斜刮泥板_{k}");
            let tie_n = format!("{p}_上拉杆_{k}");
            let post_n = format!("{p}_桁架竖杆_{k}");
            let bot_n = format!("{p}_底小刮板_{k}");

            oriented_strut(&arm_n, [cx + dir * r_lo, cy, z_lo], [cx + dir * r_hi, cy, z_hi], 34.0, 46.0)?;
            oriented_strut(&bl_n, [cx + dir * r_lo, cy + dir * 40.0, z_lo - 10.0], [cx + dir * r_hi, cy + dir * 40.0, z_hi - 10.0], 14.0, 120.0)?;
            oriented_strut(&tie_n, [cx + dir * 70.0, cy, z_hi], [cx + dir * r_hi, cy, z_hi], 30.0, 36.0)?;
            let rm = (r_lo + r_hi) * 0.52;
            let zm = z_lo + (z_hi - z_lo) * 0.52;
            box_center(&post_n, [cx + dir * rm, cy, (zm + z_hi) * 0.5], 28.0, 28.0, (z_hi - zm).max(80.0))?;
            box_center(&bot_n, [cx + dir * 145.0, cy + dir * 35.0, z_shaft_bot + 55.0], 170.0, 14.0, 95.0)?;
            paint_opaque(&[&arm_n, &bl_n, &tie_n, &post_n, &bot_n], Palette::SCRAPER_ORANGE, 0.45, 0.52);
        }
    }
    Ok(())
}
