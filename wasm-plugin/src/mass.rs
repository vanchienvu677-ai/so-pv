//! 压力容器主构件与附属件单一质量/容积/内表面积计算引擎（SSOT）。
//!
//! 停靠面板（`panel.rs`）与工程 BOM 导出（`export.rs`）共同调用本模块，
//! 彻底消除两处各自维护算重公式造成的面板总重与 BOM 总重漂移。

use crate::catalog;
use crate::schema::{Attachment, MainComponent};
use std::f64::consts::PI;

/// 2:1 标准椭圆封头内表面积因子：`1 + ln(2 + sqrt(3)) / (2*sqrt(3)) ≈ 1.380173`
pub const ELL_AREA_FACTOR: f64 = 1.380_172_998;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MainGeoMetrics {
    pub volume_m3: f64,
    pub inner_area_m2: f64,
    pub metal_kg: f64,
}

/// 统一解析主构件的折算内径 `Di`（mm）与名义壁厚 `δn`（mm）。
pub fn main_di_tn(c: &MainComponent) -> (f64, f64) {
    let d = c
        .params
        .get("diameter_mm")
        .or_else(|| c.params.get("large_diameter_mm"))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let tn = c
        .params
        .get("nominal_thickness_mm")
        .or_else(|| c.params.get("thickness_mm"))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let basis = c
        .params
        .get("diameter_basis")
        .and_then(|v| v.as_str())
        .unwrap_or("ID");
    let di = if basis.eq_ignore_ascii_case("OD") {
        (d - 2.0 * tn).max(0.0)
    } else {
        d.max(0.0)
    };
    (di, tn)
}

/// 计算单件主构件的内容积（m³）、内表面积（m²）与理论金属净重（kg）。
pub fn main_component_metrics(c: &MainComponent) -> MainGeoMetrics {
    let (di, t) = main_di_tn(c);
    let ri = di * 0.5;
    let ro = ri + t;
    let rho = catalog::density_kg_m3(
        c.params
            .get("material")
            .and_then(|v| v.as_str())
            .unwrap_or("Q345R"),
    );

    match c.kind.as_str() {
        "shell" => {
            let len = c
                .params
                .get("length_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            MainGeoMetrics {
                volume_m3: PI * ri * ri * len * 1e-9,
                inner_area_m2: PI * di * len * 1e-6,
                metal_kg: PI * (ro * ro - ri * ri) * len * 1e-9 * rho,
            }
        }
        "elliptical_head" => {
            let h2 = c
                .params
                .get("straight_flange_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(40.0);
            let bi = di * 0.25;
            let bo = bi + t;
            let v_in = (2.0 / 3.0) * PI * ri * ri * bi + PI * ri * ri * h2;
            let v_out = (2.0 / 3.0) * PI * ro * ro * bo + PI * ro * ro * h2;
            MainGeoMetrics {
                volume_m3: v_in * 1e-9,
                inner_area_m2: (PI * ri * ri * ELL_AREA_FACTOR + PI * di * h2) * 1e-6,
                metal_kg: (v_out - v_in).max(0.0) * 1e-9 * rho,
            }
        }
        "spherical_head" => {
            let h2 = c
                .params
                .get("straight_flange_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(25.0);
            let v_in = (2.0 / 3.0) * PI * ri.powi(3) + PI * ri * ri * h2;
            let v_out = (2.0 / 3.0) * PI * ro.powi(3) + PI * ro * ro * h2;
            MainGeoMetrics {
                volume_m3: v_in * 1e-9,
                inner_area_m2: (2.0 * PI * ri * ri + PI * di * h2) * 1e-6,
                metal_kg: (v_out - v_in).max(0.0) * 1e-9 * rho,
            }
        }
        "dished_head" => {
            let h2 = c
                .params
                .get("straight_flange_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(25.0);
            let hi = di * 0.1938;
            let v_in = PI * hi * (3.0 * ri * ri + hi * hi) / 6.0 + PI * ri * ri * h2;
            let v_out =
                PI * (hi + t) * (3.0 * ro * ro + (hi + t).powi(2)) / 6.0 + PI * ro * ro * h2;
            MainGeoMetrics {
                volume_m3: v_in * 1e-9,
                inner_area_m2: (PI * (ri * ri + hi * hi) + PI * di * h2) * 1e-6,
                metal_kg: (v_out - v_in).max(0.0) * 1e-9 * rho,
            }
        }
        "flat_head" => {
            let fh_type = c
                .params
                .get("flat_head_type")
                .and_then(|v| v.as_str())
                .unwrap_or("welded");
            let total_d = c
                .params
                .get("total_depth_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(t);
            let r_plate = if fh_type == "bolted_blind" {
                c.params
                    .get("flange_od_mm")
                    .and_then(|v| v.as_f64())
                    .map(|d| d * 0.5)
                    .unwrap_or(ro)
            } else {
                ro
            };
            let plate_vol = PI * r_plate * r_plate * t;
            let sf_len = if fh_type == "flanged" {
                (total_d - t).max(0.0)
            } else {
                0.0
            };
            let sf_vol = PI * (ro * ro - ri * ri).max(0.0) * sf_len;
            MainGeoMetrics {
                volume_m3: PI * ri * ri * sf_len * 1e-9,
                inner_area_m2: (PI * ri * ri + 2.0 * PI * ri * sf_len) * 1e-6,
                metal_kg: (plate_vol + sf_vol) * 1e-9 * rho,
            }
        }
        "cone" => {
            let basis = c
                .params
                .get("diameter_basis")
                .and_then(|v| v.as_str())
                .unwrap_or("ID");
            let dl = c
                .params
                .get("large_diameter_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(di);
            let ds = c
                .params
                .get("small_diameter_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(di * 0.5);
            let r_li = if basis.eq_ignore_ascii_case("OD") {
                (dl - 2.0 * t).max(0.0) * 0.5
            } else {
                dl * 0.5
            };
            let r_si = if basis.eq_ignore_ascii_case("OD") {
                (ds - 2.0 * t).max(0.0) * 0.5
            } else {
                ds * 0.5
            };
            let r_lo = r_li + t;
            let r_so = r_si + t;
            let len = c
                .params
                .get("length_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let h_l = c
                .params
                .get("straight_flange_large_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0)
                .max(0.0);
            let h_s = c
                .params
                .get("straight_flange_small_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0)
                .max(0.0);
            let h_cone = (len - h_l - h_s).max(0.0);
            let v_in = (PI * h_cone / 3.0) * (r_li * r_li + r_li * r_si + r_si * r_si)
                + PI * r_li * r_li * h_l
                + PI * r_si * r_si * h_s;
            let v_out = (PI * h_cone / 3.0) * (r_lo * r_lo + r_lo * r_so + r_so * r_so)
                + PI * r_lo * r_lo * h_l
                + PI * r_so * r_so * h_s;
            let slant = ((r_li - r_si).powi(2) + h_cone * h_cone).sqrt();
            let inner_area = PI * (r_li + r_si) * slant + 2.0 * PI * (r_li * h_l + r_si * h_s);
            MainGeoMetrics {
                volume_m3: v_in * 1e-9,
                inner_area_m2: inner_area * 1e-6,
                metal_kg: (v_out - v_in).max(0.0) * 1e-9 * rho,
            }
        }
        _ => MainGeoMetrics::default(),
    }
}

/// 便捷获取单件主构件理论金属净重（kg）。
pub fn main_mass_kg(c: &MainComponent) -> f64 {
    main_component_metrics(c).metal_kg
}

/// 计算单件附属件的理论金属净重（kg），面板汇总与 BOM 明细共用。
pub fn attachment_mass_kg(att: &Attachment) -> f64 {
    let rho = catalog::density_kg_m3(
        att.params
            .get("material")
            .and_then(|v| v.as_str())
            .unwrap_or("Q345R"),
    );
    match att.kind.as_str() {
        "nozzle_manhole" => {
            let od = att
                .params
                .get("pipe_od_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let wall = att
                .params
                .get("pipe_thickness_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let with_flange = att
                .params
                .get("with_flange")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let flg_od = if with_flange {
                att.params
                    .get("flange_od_mm")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0)
            } else {
                0.0
            };
            let flg_t = if with_flange {
                att.params
                    .get("flange_thickness_mm")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0)
            } else {
                0.0
            };
            let inner = att
                .params
                .get("inner_protrusion_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let raw_len = att
                .params
                .get("h1_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or_else(|| {
                    // 旧模型 projection_mm 为“外伸总高”，有法兰时扣法兰与盖厚得到筒节高度。
                    let proj = att
                        .params
                        .get("projection_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let ct = att
                        .params
                        .get("cover_thickness_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    if proj > 0.0 {
                        (proj - flg_t - ct).max(60.0)
                    } else {
                        0.0
                    }
                });
            let len = if with_flange && flg_od > od && flg_t > 0.0 {
                (raw_len - if att.params.get("h1_mm").is_some() { flg_t } else { 0.0 }).max(0.0)
                    + inner
            } else {
                raw_len + inner
            };
            let r_out = od * 0.5;
            let r_in = (r_out - wall).max(0.0);
            let metal_mm3 = PI * (r_out * r_out - r_in * r_in) * len;
            let rf_od = if with_flange {
                att.params
                    .get("rf_od_mm")
                    .or_else(|| att.params.get("flange_rf_od_mm"))
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0)
            } else {
                0.0
            };
            let rating_str = att
                .params
                .get("pressure_rating")
                .or_else(|| att.params.get("rating"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let rating_up = rating_str.to_ascii_uppercase();
            let rf_h = if rf_od > od + 4.0 {
                if rating_up.contains("600")
                    || rating_up.contains("900")
                    || rating_up.contains("1500")
                    || rating_up.contains("2500")
                    || rating_up.contains("PN100")
                    || rating_up.contains("PN160")
                {
                    6.4
                } else {
                    2.0
                }
            } else {
                0.0
            };
            let flg_base_t = (flg_t - rf_h).max(0.0);
            let flg_mm3 = if flg_od > od && flg_base_t > 0.0 {
                let r_f = flg_od * 0.5;
                PI * (r_f * r_f - r_in * r_in).max(0.0) * flg_base_t
            } else {
                0.0
            };
            let rf_mm3 = if rf_od > od + 4.0 && rf_h > 0.0 {
                PI * ((rf_od * 0.5).powi(2) - r_in * r_in).max(0.0) * rf_h
            } else {
                0.0
            };
            let hub_od = if with_flange {
                att.params
                    .get("hub_od_mm")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0)
            } else {
                0.0
            };
            let hub_len = if with_flange {
                att.params
                    .get("hub_len_mm")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0)
            } else {
                0.0
            };
            let hub_mm3 = if hub_od > od + 0.5 && hub_len > 0.0 {
                let r1 = od * 0.5;
                let r2 = hub_od * 0.5;
                let frustum = PI * hub_len / 3.0 * (r1 * r1 + r1 * r2 + r2 * r2);
                (frustum - PI * r_in * r_in * hub_len).max(0.0)
            } else {
                0.0
            };
            let cover_t = att
                .params
                .get("cover_thickness_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let cover_mm3 = if cover_t > 0.0 && flg_od > 0.0 {
                PI * (flg_od * 0.5).powi(2) * cover_t
            } else if att.params.get("with_blind").and_then(|v| v.as_bool()) == Some(true)
                && flg_od > 0.0
                && flg_t > 0.0
            {
                PI * (flg_od * 0.5).powi(2) * flg_t
            } else {
                0.0
            };
            (metal_mm3 + flg_mm3 + rf_mm3 + hub_mm3 + cover_mm3) * 1e-9 * rho
        }
        "repad" => {
            if let Some(w) = att.params.get("geometry_mass_kg").and_then(|v| v.as_f64()) {
                return w;
            }
            let d_pad = att
                .params
                .get("repad_od_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let t_pad = att
                .params
                .get("thickness_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let r_out = d_pad * 0.5;
            if let Some(d_pipe) = att.params.get("pipe_od_mm").and_then(|v| v.as_f64()) {
                let r_in = (d_pipe * 0.5).min(r_out);
                PI * (r_out * r_out - r_in * r_in).max(0.0) * t_pad * 1e-9 * rho
            } else {
                0.75 * PI * r_out * r_out * t_pad * 1e-9 * rho
            }
        }
        "saddle" => {
            if let Some(w) = att.params.get("geometry_mass_kg").and_then(|v| v.as_f64()) {
                return w;
            }
            let width = att
                .params
                .get("saddle_width_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let web_t = att
                .params
                .get("web_thickness_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let base_t = att
                .params
                .get("base_plate_thickness_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let base_w = att
                .params
                .get("base_width_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let h = att
                .params
                .get("center_height_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let r_shell = att
                .params
                .get("shell_od_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0)
                * 0.5;
            let approx_h = (h - r_shell * 0.7).max(100.0);
            (base_w * base_t * width + (base_w * 0.75) * approx_h * web_t) * 1e-9 * rho
        }
        "stiffener_ring" => {
            let r_shell = att
                .params
                .get("shell_od_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(2000.0)
                * 0.5;
            let web_h = att
                .params
                .get("web_height_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(100.0);
            let web_t = att
                .params
                .get("web_thickness_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(10.0);
            let flg_w = att
                .params
                .get("flange_width_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let flg_t = att
                .params
                .get("flange_thickness_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            (web_h * web_t + flg_w * flg_t) * 2.0 * PI * (r_shell + web_h * 0.5) * 1e-9 * rho
        }
        "vertical_support" => {
            let stype = att
                .params
                .get("support_type")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            match stype {
                "skirt" => {
                    let r_shell = att
                        .params
                        .get("shell_od_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(2000.0)
                        * 0.5;
                    let sk_len = att
                        .params
                        .get("skirt_cylinder_length_mm")
                        .or_else(|| att.params.get("skirt_length_mm"))
                        .and_then(|v| v.as_f64())
                        .unwrap_or(2000.0);
                    let sk_t = att
                        .params
                        .get("skirt_thickness_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(12.0);
                    let br_w = att
                        .params
                        .get("base_ring_width_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(180.0);
                    let br_t = att
                        .params
                        .get("base_ring_thickness_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(28.0);
                    let v_cyl = 2.0 * PI * (r_shell - sk_t * 0.5).max(50.0) * sk_t * sk_len;
                    let v_ring = 2.0 * PI * r_shell * br_w * br_t;
                    (v_cyl + v_ring) * 1e-9 * rho
                }
                "ear_lug" => {
                    let count = att
                        .params
                        .get("count")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(4.0);
                    let model = att
                        .params
                        .get("ear_model")
                        .and_then(|v| v.as_str())
                        .unwrap_or("B6");
                    let dims = catalog::ear_lug_dims(model);
                    let v_one = dims.base_width_mm * dims.base_depth_mm * dims.base_thk_mm
                        + 2.0 * dims.height_mm * dims.base_depth_mm * 0.6 * dims.web_thk_mm
                        + (dims.base_width_mm + 70.0) * (dims.height_mm + 80.0) * dims.pad_thk_mm;
                    count * v_one * 1e-9 * rho
                }
                "leg" => {
                    let count = att
                        .params
                        .get("count")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(4.0);
                    let od = att
                        .params
                        .get("leg_od_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(114.3);
                    let wall = att
                        .params
                        .get("leg_wall_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(6.0);
                    let len = att
                        .params
                        .get("leg_length_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(1200.0);
                    let bw = att
                        .params
                        .get("base_width_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(od + 80.0);
                    let bt = att
                        .params
                        .get("base_thk_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(16.0);
                    let r_o = od * 0.5;
                    let r_i = (r_o - wall).max(0.0);
                    let v_one = PI * (r_o * r_o - r_i * r_i) * len + bw * bw * bt;
                    count * v_one * 1e-9 * rho
                }
                "rigid_ring" => {
                    if let Some(m_kg) = att.params.get("mass_kg").and_then(|v| v.as_f64()) {
                        m_kg
                    } else {
                        let ser = att
                            .params
                            .get("ring_series")
                            .and_then(|v| v.as_str())
                            .unwrap_or("A");
                        let di = att
                            .params
                            .get("di_mm")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(2000.0);
                        catalog::ring_support_dims(ser, di).mass_kg
                    }
                }
                "bracket" => {
                    let count = att
                        .params
                        .get("count")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(4.0);
                    let model = att
                        .params
                        .get("bracket_model")
                        .and_then(|v| v.as_str())
                        .unwrap_or("A");
                    let di = att
                        .params
                        .get("di_mm")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(1600.0);
                    let dims = catalog::bracket_support_dims(model, di);
                    let v_one = dims.base_l_mm * dims.base_b_mm * dims.base_thk_mm
                        + dims.height_mm * dims.base_l_mm * dims.web_thk_mm * 2.0
                        + dims.pad_w_mm * dims.pad_h_mm * dims.pad_thk_mm;
                    count * v_one * 1e-9 * rho
                }
                _ => 0.0,
            }
        }
        "heating_coil" => {
            let d_coil = att
                .params
                .get("coil_diameter_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let tube_od = att
                .params
                .get("tube_od_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(57.0);
            let turns = att
                .params
                .get("turns")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let tube_wall = att
                .params
                .get("pipe_thickness_mm")
                .or_else(|| att.params.get("wall_thickness_mm"))
                .and_then(|v| v.as_f64())
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(3.5);
            let r_o = tube_od * 0.5;
            let r_i = (r_o - tube_wall).max(0.0);
            PI * (r_o * r_o - r_i * r_i) * PI * d_coil * turns * 1e-9 * rho
        }
        "tube_bundle" | "agitator" => att
            .params
            .get("total_mass_kg")
            .or_else(|| att.params.get("mass_kg"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0),
        "lifting_lug" => {
            let style = att
                .params
                .get("lug_style")
                .and_then(|v| v.as_str())
                .unwrap_or("SP");
            let load_t = att
                .params
                .get("load_ton")
                .and_then(|v| v.as_f64())
                .unwrap_or(5.0);
            if style.eq_ignore_ascii_case("AX") {
                let ax = catalog::ax_trunnion_lug_dims(load_t);
                let r_po = ax.pipe_od_mm * 0.5;
                let r_pi = (r_po - ax.pipe_thk_mm).max(6.0);
                let r_end = ax.end_plate_od_mm * 0.5;
                let r_pad = ax.pad_od_mm * 0.5;
                let pipe_len = if ax.series == "AXA" {
                    ax.length_l_mm
                } else {
                    ax.length_l_mm + 2.0 * ax.end_plate_thk_mm
                };
                let pipe_v = PI * (r_po * r_po - r_pi * r_pi).max(0.0) * pipe_len;
                let end_v = if ax.series == "AXA" {
                    // AXA 实心封端圆盘挡板
                    PI * r_end * r_end * ax.end_plate_thk_mm
                } else {
                    // AXB/AXC 环形套焊挡板
                    PI * (r_end * r_end - r_po * r_po).max(0.0) * ax.end_plate_thk_mm
                };
                let pad_v = PI * (r_pad * r_pad - r_pi * r_pi).max(0.0) * ax.pad_thk_mm;
                let rib_v = if ax.series == "AXB" {
                    2.0 * (2.0 * r_pi) * ax.pipe_thk_mm * pipe_len
                } else if ax.series == "AXC" {
                    4.0 * (2.0 * r_pi * 0.85) * ax.pipe_thk_mm * pipe_len
                } else {
                    0.0
                };
                (pipe_v + end_v + pad_v + rib_v) * 1e-9 * rho
            } else {
                let dims = catalog::lifting_lug_dims_for(style, load_t);
                let hole_area = PI * (dims.hole_dia_mm * 0.5).powi(2);
                let lug_area = if style.eq_ignore_ascii_case("SP") {
                    let rect_h = dims.hole_center_mm;
                    let top_semi = 0.5 * PI * (dims.width_mm * 0.5).powi(2);
                    let slot_area = dims.slot_width_mm * dims.slot_height_mm;
                    (dims.width_mm * rect_h + top_semi - slot_area - hole_area).max(0.0)
                } else {
                    let avg_w = 0.5 * (dims.width_mm + dims.bottom_width_mm);
                    let top_semi = 0.5 * PI * (dims.width_mm * 0.5).powi(2);
                    (avg_w * dims.hole_center_mm + top_semi - hole_area).max(0.0)
                };
                let ring_vol = if dims.ring_od_mm > dims.hole_dia_mm && dims.ring_thk_mm > 0.0 {
                    let ring_a = PI
                        * ((dims.ring_od_mm * 0.5).powi(2) - (dims.hole_dia_mm * 0.5).powi(2))
                            .max(0.0);
                    2.0 * ring_a * dims.ring_thk_mm
                } else {
                    0.0
                };
                let pad_w = dims.pad_width_mm.max(dims.bottom_width_mm + 24.0);
                let pad_vol = pad_w * dims.pad_height_mm * dims.pad_thk_mm;
                let vol = lug_area * dims.thickness_mm + ring_vol + pad_vol;
                vol * 1e-9 * rho
            }
        }
        "vessel_flange" => {
            let od = att
                .params
                .get("od_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let dn = att.params.get("dn").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let thk = att
                .params
                .get("thickness_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let total_h = att
                .params
                .get("total_height_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(thk);
            let r_o = od * 0.5;
            let r_i = dn * 0.5;
            let v_ring = PI * (r_o * r_o - r_i * r_i).max(0.0) * thk;
            let neck_h = (total_h - thk).max(0.0);
            let r_neck = (r_i + 36.0).min(r_o);
            let v_neck = PI * (r_neck * r_neck - r_i * r_i).max(0.0) * neck_h;
            (v_ring + v_neck) * 1e-9 * rho
        }
        "insulation_ring" => {
            let r_shell = att
                .params
                .get("shell_od_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(2000.0)
                * 0.5;
            let w = att
                .params
                .get("ring_width_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(65.0);
            let t_r = att
                .params
                .get("thickness_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(6.0);
            2.0 * PI * (r_shell + w * 0.5) * w * t_r * 1e-9 * rho
        }
        "tray_support_ring" => {
            let di = att
                .params
                .get("diameter_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(1600.0);
            let w = att
                .params
                .get("ring_width_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(65.0);
            let t_r = att
                .params
                .get("thickness_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(10.0);
            2.0 * PI * (di * 0.5 - w * 0.5).max(50.0) * w * t_r * 1e-9 * rho
        }
        "liquid_distributor" | "liquid_collector" => {
            let d = att
                .params
                .get("diameter_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(1600.0);
            let h = att
                .params
                .get("height_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(200.0);
            let t_p = att
                .params
                .get("thickness_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(5.0);
            (PI * (d * 0.5).powi(2) + PI * d * h) * t_p * 1e-9 * rho
        }
        "demister" => {
            if let Some(w) = att.params.get("mass_kg").and_then(|v| v.as_f64()) {
                return w;
            }
            let d = att
                .params
                .get("diameter_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let h = att
                .params
                .get("height_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(150.0);
            PI * (d * 0.5).powi(2) * h * 1e-9 * (rho * 0.12)
        }
        "impingement_plate" => {
            if let Some(w) = att.params.get("mass_kg").and_then(|v| v.as_f64()) {
                return w;
            }
            let d = att
                .params
                .get("diameter_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let t = att
                .params
                .get("thickness_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(6.0);
            PI * (d * 0.5).powi(2) * t * 1e-9 * rho
        }
        "vortex_breaker" => {
            if let Some(w) = att.params.get("mass_kg").and_then(|v| v.as_f64()) {
                return w;
            }
            let span = att
                .params
                .get("diameter_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let h = att
                .params
                .get("height_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(100.0);
            let blades = att
                .params
                .get("blade_count")
                .and_then(|v| v.as_f64())
                .unwrap_or(4.0);
            blades * (span * 0.5) * h * 6.0 * 1e-9 * rho
        }
        "packing_support" => {
            if let Some(w) = att.params.get("mass_kg").and_then(|v| v.as_f64()) {
                return w;
            }
            let d = att
                .params
                .get("diameter_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let h = att
                .params
                .get("height_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(40.0);
            PI * (d * 0.5).powi(2) * h * 0.25 * 1e-9 * rho
        }
        "safety_valve"
        | "rupture_disc"
        | "breather_valve"
        | "flame_arrestor"
        | "elbow"
        | "tee"
        | "reducer"
        | "pipe_cap"
        | "spectacle_blind"
        | "steel_beam"
        | "platform"
        | "ladder"
        | "lining"
        | "sight_glass"
        | "level_gauge"
        | "nameplate"
        | "earthing_lug" => att
            .params
            .get("mass_kg")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0),
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Map};

    #[test]
    fn shell_and_rigid_ring_mass_match_expected() {
        let shell = MainComponent {
            id: "shell_1".into(),
            kind: "shell".into(),
            component: "SHELL_1".into(),
            params: json!({
                "diameter_basis": "ID",
                "diameter_mm": 2000.0,
                "nominal_thickness_mm": 10.0,
                "length_mm": 4000.0,
                "material": "Q345R"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        };
        let m = main_component_metrics(&shell);
        assert!((m.metal_kg - 1982.89).abs() < 1.0);
        assert!((m.volume_m3 - 4.0 * PI).abs() < 1e-3);

        let ring = Attachment {
            id: "vs_1".into(),
            kind: "vertical_support".into(),
            parent_id: Some("shell_1".into()),
            component: None,
            params: json!({
                "support_type": "rigid_ring",
                "ring_series": "A",
                "di_mm": 2000.0
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        };
        assert_eq!(attachment_mass_kg(&ring), 821.0);

        let rd = Attachment {
            id: "rupture_disc_1".into(),
            kind: "rupture_disc".into(),
            parent_id: Some("shell_1".into()),
            component: None,
            params: json!({ "dn": 100, "pn_bar": 16, "mass_kg": 11.2 })
                .as_object()
                .cloned()
                .unwrap(),
            extra: Map::new(),
        };
        assert_eq!(attachment_mass_kg(&rd), 11.2);

        let eb = Attachment {
            id: "elbow_1".into(),
            kind: "elbow".into(),
            parent_id: Some("shell_1".into()),
            component: None,
            params: json!({ "dn": 100, "elbow_radius_kind": "LR", "mass_kg": 3.83 })
                .as_object()
                .cloned()
                .unwrap(),
            extra: Map::new(),
        };
        assert_eq!(attachment_mass_kg(&eb), 3.83);

        let sg = Attachment {
            id: "sight_glass_1".into(),
            kind: "sight_glass".into(),
            parent_id: Some("shell_1".into()),
            component: None,
            params: json!({ "dn": 100, "mass_kg": 24.5 }).as_object().cloned().unwrap(),
            extra: Map::new(),
        };
        assert_eq!(attachment_mass_kg(&sg), 24.5);

        let ax = Attachment {
            id: "lug_ax_1".into(),
            kind: "lifting_lug".into(),
            parent_id: Some("shell_1".into()),
            component: None,
            params: json!({ "lug_style": "AX", "load_ton": 5.0 })
                .as_object()
                .cloned()
                .unwrap(),
            extra: Map::new(),
        };
        let ax_kg = attachment_mass_kg(&ax);
        assert!(ax_kg > 5.0 && ax_kg < 25.0, "AX-5t 空心轴式吊耳净重应合理：{ax_kg}");

        let no_flg = Attachment {
            id: "n_no_flg".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("shell_1".into()),
            component: None,
            params: json!({
                "pipe_od_mm": 114.3,
                "pipe_thickness_mm": 6.0,
                "projection_mm": 200.0,
                "flange_od_mm": 220.0,
                "flange_thickness_mm": 20.0,
                "with_flange": false,
                "material": "Q345R"
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Map::new(),
        };
        let with_flg = Attachment {
            params: {
                let mut m = no_flg.params.clone();
                m.insert("with_flange".into(), json!(true));
                m
            },
            ..no_flg.clone()
        };
        assert!(attachment_mass_kg(&no_flg) < attachment_mass_kg(&with_flg));

        for (kind, extra_json) in [
            ("demister", json!({ "diameter_mm": 1600.0, "height_mm": 150.0 })),
            ("impingement_plate", json!({ "diameter_mm": 300.0, "thickness_mm": 6.0 })),
            ("vortex_breaker", json!({ "diameter_mm": 200.0, "height_mm": 100.0, "blade_count": 4 })),
            ("packing_support", json!({ "diameter_mm": 1600.0, "height_mm": 40.0 })),
        ] {
            let att = Attachment {
                id: format!("i_{kind}"),
                kind: kind.into(),
                parent_id: Some("shell_1".into()),
                component: None,
                params: extra_json.as_object().cloned().unwrap(),
                extra: Map::new(),
            };
            assert!(attachment_mass_kg(&att) > 0.0, "{kind} 净重应大于 0");
        }
    }
}
