//! 槽体外壳、任意隔板（全墙/下过水/溢流堰/开孔）、可拆顶盖、中空 `solid.loft` 泥斗与防腐内衬。

use crate::cad::{
    box_corner, cut_box_center, hide_sketches, paint_opaque, shell_color_for_material, Palette,
};
use crate::craft::plugin::types::PluginError;
use crate::store::cmd;
use env_schema::{BasinSpec, HopperSpec, LiningKind, PartitionFlowType, TopStyle};
use serde_json::json;

/// 构造单个矩形截面草图（用于中空四棱台泥斗 `solid.loft`）。
fn make_rect_sketch(name: &str, cx: f64, cy: f64, z: f64, lx: f64, ly: f64) -> Result<String, PluginError> {
    let sk = cmd(
        "sketch.create",
        json!({
            "plane": {
                "origin": [0.0, 0.0, z],
                "x_dir": [1.0, 0.0, 0.0],
                "y_dir": [0.0, 1.0, 0.0]
            },
            "name": name
        }),
    )?;
    let sk_id = sk
        .get("sketch")
        .or_else(|| sk.get("id"))
        .and_then(|v| v.as_u64().map(|n| n.to_string()).or_else(|| v.as_str().map(|s| s.to_string())))
        .unwrap_or_else(|| name.to_string());
    let _ = cmd(
        "sketch.rectangle.two_point",
        json!({
            "p0": [cx - lx * 0.5, cy - ly * 0.5],
            "p1": [cx + lx * 0.5, cy + ly * 0.5]
        }),
    )?;
    let _ = cmd("sketch.finish", json!({}))?;
    Ok(sk_id)
}

/// 生成单座真实壁厚中空四棱台斜壁泥斗，并隐藏全部 4 个辅助草图。
fn build_hollow_hopper(tag: &str, origin: [f64; 3], hp: &HopperSpec, color: &str) -> Result<String, PluginError> {
    let cx = origin[0] + hp.center_xy_mm[0];
    let cy = origin[1] + hp.center_xy_mm[1];
    let zb = origin[2] + hp.bot_z_offset_mm;
    let zt = zb + hp.depth_mm;

    let mut sk_names = Vec::new();
    let s_ob = format!("{tag}_{}_外底", hp.id);
    let s_ot = format!("{tag}_{}_外顶", hp.id);
    let s_ib = format!("{tag}_{}_内底", hp.id);
    let s_it = format!("{tag}_{}_内顶", hp.id);

    make_rect_sketch(&s_ob, cx, cy, zb, hp.bot_size_mm[0], hp.bot_size_mm[1])?;
    make_rect_sketch(&s_ot, cx, cy, zt, hp.top_size_mm[0], hp.top_size_mm[1])?;
    sk_names.push(s_ob.clone());
    sk_names.push(s_ot.clone());

    let body_name = format!("{tag}_{}_斜壁泥斗", hp.id);
    let _ = cmd(
        "solid.loft",
        json!({
            "sections": [
                { "sketch": s_ob, "profile": 0 },
                { "sketch": s_ot, "profile": 0 }
            ],
            "operation": "new_body",
            "body_name": body_name
        }),
    )?;

    // 内腔切除（底顶各外伸 4 mm 保证彻底贯通成 10 面中空闭实体）
    let t = hp.thk_mm.max(4.0);
    make_rect_sketch(
        &s_ib,
        cx,
        cy,
        zb - 4.0,
        (hp.bot_size_mm[0] - 2.0 * t).max(40.0),
        (hp.bot_size_mm[1] - 2.0 * t).max(40.0),
    )?;
    make_rect_sketch(
        &s_it,
        cx,
        cy,
        zt + 4.0,
        (hp.top_size_mm[0] - 2.0 * t).max(80.0),
        (hp.top_size_mm[1] - 2.0 * t).max(80.0),
    )?;
    sk_names.push(s_ib.clone());
    sk_names.push(s_it.clone());

    let cut_res = cmd(
        "solid.loft",
        json!({
            "sections": [
                { "sketch": s_ib, "profile": 0 },
                { "sketch": s_it, "profile": 0 }
            ],
            "operation": "cut",
            "participants": [body_name]
        }),
    );
    // 无论成功与否均隐藏辅助草图，避免视图残留白线框
    hide_sketches(&sk_names);
    cut_res?;

    paint_opaque(&[&body_name], color, 0.58, 0.48);
    Ok(body_name)
}

/// 构建槽体底板、四周边壁、任意横/纵隔板、可拆顶盖及泥斗。
pub fn build_basin_shell(b: &BasinSpec) -> Result<(), PluginError> {
    let [ox, oy, oz] = b.origin_mm;
    let (l, w, h) = (b.length_mm, b.width_mm, b.height_mm);
    let (bt, wt) = (b.bottom_thk_mm, b.wall_thk_mm);
    let color = shell_color_for_material(&b.material);

    let bot_n = format!("{}_底板", b.tag);
    let fw_n = format!("{}_前壁", b.tag);
    let bw_n = format!("{}_后壁", b.tag);
    let lw_n = format!("{}_左端", b.tag);
    let rw_n = format!("{}_右端", b.tag);

    box_corner(&bot_n, [ox, oy, oz], l, w, bt)?;
    box_corner(&fw_n, [ox, oy, oz], l, wt, h)?;
    box_corner(&bw_n, [ox, oy + w - wt, oz], l, wt, h)?;
    box_corner(&lw_n, [ox, oy, oz], wt, w, h)?;
    box_corner(&rw_n, [ox + l - wt, oy, oz], wt, w, h)?;
    paint_opaque(&[&bot_n, &fw_n, &bw_n, &lw_n, &rw_n], color, 0.55, 0.45);

    // 通用横/纵/折流隔板（支持满高、下过水、溢流堰、过水方孔）
    for pt in &b.partitions {
        let p_name = format!("{}_隔板_{}", b.tag, pt.id);
        let full_h = pt.height_mm.unwrap_or(h);
        let (z0, pz) = match pt.flow_type {
            PartitionFlowType::Underflow { bottom_gap_mm } => (
                oz + bottom_gap_mm.min(full_h * 0.5),
                (full_h - bottom_gap_mm).max(200.0),
            ),
            PartitionFlowType::OverflowWeir { top_gap_mm } => (
                oz + bt,
                (full_h - top_gap_mm - bt).max(200.0),
            ),
            PartitionFlowType::FullWall | PartitionFlowType::Ported { .. } => (oz + bt, (full_h - bt).max(200.0)),
        };
        let span = (pt.span_mm[1] - pt.span_mm[0]).max(50.0);
        if pt.normal_axis.eq_ignore_ascii_case("X") {
            box_corner(
                &p_name,
                [ox + pt.position_mm - pt.thk_mm * 0.5, oy + pt.span_mm[0], z0],
                pt.thk_mm,
                span,
                pz,
            )?;
            if let PartitionFlowType::Ported { port_w_mm, port_h_mm } = pt.flow_type {
                cut_box_center(
                    [ox + pt.position_mm, oy + (pt.span_mm[0] + pt.span_mm[1]) * 0.5, z0 + port_h_mm * 0.6],
                    pt.thk_mm + 20.0,
                    port_w_mm,
                    port_h_mm,
                    &[&p_name],
                )?;
            }
        } else {
            box_corner(
                &p_name,
                [ox + pt.span_mm[0], oy + pt.position_mm - pt.thk_mm * 0.5, z0],
                span,
                pt.thk_mm,
                pz,
            )?;
            if let PartitionFlowType::Ported { port_w_mm, port_h_mm } = pt.flow_type {
                cut_box_center(
                    [ox + (pt.span_mm[0] + pt.span_mm[1]) * 0.5, oy + pt.position_mm, z0 + port_h_mm * 0.6],
                    port_w_mm,
                    pt.thk_mm + 20.0,
                    port_h_mm,
                    &[&p_name],
                )?;
            }
        }
        paint_opaque(&[&p_name], color, 0.55, 0.45);
    }

    // 螺栓可拆密闭平顶盖
    if let TopStyle::RemovableFlatCover { flange_width_mm, thk_mm } = b.top_style {
        let cov_n = format!("{}_可拆密闭顶盖", b.tag);
        box_corner(
            &cov_n,
            [ox - flange_width_mm, oy - flange_width_mm, oz + h],
            l + 2.0 * flange_width_mm,
            w + 2.0 * flange_width_mm,
            thk_mm,
        )?;
        paint_opaque(&[&cov_n], color, 0.58, 0.42);
    }

    // 四棱台斜壁泥斗
    for hp in b.hoppers() {
        let _ = build_hollow_hopper(&b.tag, b.origin_mm, hp, color)?;
    }

    Ok(())
}

/// 构建池底防腐内衬层（非 None 且非纯漆膜厚度过薄时建实体）。
pub fn build_lining(b: &BasinSpec) -> Result<(), PluginError> {
    let Some(ln) = &b.lining else {
        return Ok(());
    };
    if ln.kind == LiningKind::None {
        return Ok(());
    }
    let [ox, oy, oz] = b.origin_mm;
    let thk = ln.thickness_mm.max(2.0);
    let wt = b.wall_thk_mm;
    let lin_name = format!("{}_底部内衬", b.tag);
    box_corner(
        &lin_name,
        [ox + wt, oy + wt, oz + b.bottom_thk_mm],
        (b.length_mm - 2.0 * wt).max(50.0),
        (b.width_mm - 2.0 * wt).max(50.0),
        thk,
    )?;
    let col = match ln.kind {
        LiningKind::EpoxyPaint => "#4B6E82",
        LiningKind::GlassFlake => "#2D544E",
        LiningKind::Ptfe => "#E8ECEF",
        _ => Palette::LINING_RUBBER,
    };
    paint_opaque(&[&lin_name], col, 0.1, 0.85);
    Ok(())
}

/// 对池底板与底部内衬自动开出泥斗内腔方口，保证排泥流道彻底贯通。
pub fn cut_hopper_openings_in_floor(b: &BasinSpec) -> Result<(), PluginError> {
    let hoppers = b.hoppers();
    if hoppers.is_empty() {
        return Ok(());
    }
    let [ox, oy, oz] = b.origin_mm;
    let bot_n = format!("{}_底板", b.tag);
    let lin_n = format!("{}_底部内衬", b.tag);
    let has_lining = b.lining.as_ref().is_some_and(|l| l.kind != LiningKind::None);
    let targets: Vec<&str> = if has_lining { vec![&bot_n, &lin_n] } else { vec![&bot_n] };

    for hp in hoppers {
        let [wx, wy] = hp.inner_opening_at_z_offset(0.0);
        if wx > 40.0 && wy > 40.0 {
            cut_box_center(
                [ox + hp.center_xy_mm[0], oy + hp.center_xy_mm[1], oz + b.bottom_thk_mm * 0.5 + 2.0],
                wx,
                wy,
                b.bottom_thk_mm + 40.0,
                &targets,
            )?;
        }
    }
    Ok(())
}
