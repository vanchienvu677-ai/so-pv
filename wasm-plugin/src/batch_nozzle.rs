//! CSV 多行文本批量导入管口（`pv-batch-nozzle`）。
//!
//! 设计约束（与规划 v1.6 §2.2/§5.4 一致）：
//! - 表单绝不使用 `array<object>`（桌面端会置灰 Run 按钮），改用多行 `csv_text` 文本粘贴；
//! - 单口容错不中断事务：每行独立通过 `geometry::try_with_rollback` 执行，单行参数错误仅记入失败列表；
//! - 支持 `plugin.preview` 早退：预览阶段仅解析校验 CSV 行，避免 300 ms 防抖内重复建模。

use crate::builders::nozzle::insert_nozzle;
use crate::core::cad_ops::try_with_rollback;
use crate::core::pipeline::check_cancelled;
use crate::craft::plugin::control;
use crate::craft::plugin::types::PluginError;
use crate::error::invalid;
use crate::store;
use serde::Serialize;
use serde_json::{json, Value};

/// 单个管口（含法兰、开孔、螺栓孔切割）的最坏宿主调用数，实测约 21 次，留 1 次余量。
const ROW_CALL_PEAK: u32 = 22;

#[derive(Debug, Clone)]
pub struct BatchDefaults {
    pub parent_id: String,
    pub flange_standard: String,
    pub pressure_rating: String,
    pub facing: String,
    pub material: String,
    pub axial_ref: String,
    pub projection_mm: f64,
    pub with_bolt_holes: bool,
    pub cut_opening: bool,
}

impl Default for BatchDefaults {
    fn default() -> Self {
        Self {
            parent_id: String::new(),
            flange_standard: "HG/T 20592-2009".into(),
            pressure_rating: "PN16".into(),
            facing: "RF".into(),
            material: "S30408".into(),
            axial_ref: "left_tl".into(),
            projection_mm: 200.0,
            with_bolt_holes: true,
            cut_opening: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ParsedNozzleRow {
    pub line: usize,
    pub tag: String,
    pub parent_id: String,
    pub dn: f64,
    pub angle_deg: f64,
    pub axial_pos_mm: f64,
    pub axial_ref: String,
    pub projection_mm: f64,
    pub flange_standard: String,
    pub pressure_rating: String,
    pub facing: String,
    pub material: String,
}

fn split_csv_line(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if in_quotes {
            if c == '"' {
                if i + 1 < chars.len() && chars[i + 1] == '"' {
                    cur.push('"');
                    i += 2;
                    continue;
                }
                in_quotes = false;
            } else {
                cur.push(c);
            }
        } else if c == '"' {
            in_quotes = true;
        } else if c == ',' || c == '\t' || c == ';' {
            out.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(c);
        }
        i += 1;
    }
    out.push(cur.trim().to_string());
    out
}

fn normalize_header(raw: &str) -> &'static str {
    let s = raw.trim().to_ascii_lowercase();
    match s.as_str() {
        "tag" | "nozzle" | "nozzle_tag" | "位号" | "管口位号" => "tag",
        "dn" | "公称直径" | "口径" => "dn",
        "angle" | "angle_deg" | "方位" | "方位角" => "angle_deg",
        "axial" | "axial_pos_mm" | "x" | "pos" | "轴向" | "轴向位置" => "axial_pos_mm",
        "projection" | "projection_mm" | "外伸" | "外伸长度" => "projection_mm",
        "flange_standard" | "standard" | "法兰标准" => "flange_standard",
        "pressure_rating" | "rating" | "pn" | "压力等级" => "pressure_rating",
        "facing" | "密封面" => "facing",
        "material" | "mat" | "材质" => "material",
        "axial_ref" | "ref" | "基准" | "轴向基准" => "axial_ref",
        "parent_id" | "parent" | "父构件" => "parent_id",
        _ => "",
    }
}

fn looks_like_header(cells: &[String]) -> bool {
    let matched = cells
        .iter()
        .filter(|c| !normalize_header(c).is_empty())
        .count();
    matched >= 2
}

const DEFAULT_COLUMNS: &[&str] = &[
    "tag",
    "dn",
    "angle_deg",
    "axial_pos_mm",
    "projection_mm",
    "flange_standard",
    "pressure_rating",
    "facing",
    "material",
    "axial_ref",
    "parent_id",
];

/// 纯函数解析多行 CSV 管口文本（支持自动识别中英文表头或默认列序）。
pub fn parse_csv_nozzles(
    csv_text: &str,
    defaults: &BatchDefaults,
) -> Vec<Result<ParsedNozzleRow, (usize, String)>> {
    let mut results = Vec::new();
    let mut col_map: Vec<&'static str> = DEFAULT_COLUMNS.to_vec();
    let mut header_checked = false;

    for (idx, raw_line) in csv_text.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let cells = split_csv_line(trimmed);
        if !header_checked {
            header_checked = true;
            if looks_like_header(&cells) {
                col_map = cells.iter().map(|c| normalize_header(c)).collect();
                continue;
            }
        }

        let get_col = |name: &str| -> Option<&str> {
            col_map
                .iter()
                .position(|&k| k == name)
                .and_then(|i| cells.get(i))
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
        };

        let Some(dn_raw) = get_col("dn") else {
            results.push(Err((line_no, "缺少公称直径 DN".into())));
            continue;
        };
        let dn_clean = dn_raw
            .trim_start_matches("DN")
            .trim_start_matches("dn")
            .trim();
        let Ok(dn) = dn_clean.parse::<f64>() else {
            results.push(Err((line_no, format!("DN 数值无效：{dn_raw}"))));
            continue;
        };
        if !(15.0..=800.0).contains(&dn) {
            results.push(Err((line_no, format!("DN={dn} 超出支持范围 (15~800)"))));
            continue;
        }

        let angle_deg = match get_col("angle_deg") {
            Some(s) => match s.trim_end_matches('°').parse::<f64>() {
                Ok(v) => v,
                Err(_) => {
                    results.push(Err((line_no, format!("方位角无效：{s}"))));
                    continue;
                }
            },
            None => 0.0,
        };

        let axial_pos_mm = match get_col("axial_pos_mm") {
            Some(s) => match s.parse::<f64>() {
                Ok(v) => v,
                Err(_) => {
                    results.push(Err((line_no, format!("轴向位置无效：{s}"))));
                    continue;
                }
            },
            None => {
                results.push(Err((line_no, "缺少轴向位置 axial_pos_mm".into())));
                continue;
            }
        };

        let projection_mm = match get_col("projection_mm") {
            Some(s) => match s.parse::<f64>() {
                Ok(v) if v > 0.0 => v,
                _ => {
                    results.push(Err((line_no, format!("外伸长度无效：{s}"))));
                    continue;
                }
            },
            None => defaults.projection_mm,
        };

        let parent_id = get_col("parent_id")
            .map(str::to_string)
            .unwrap_or_else(|| defaults.parent_id.clone());
        if parent_id.is_empty() {
            results.push(Err((
                line_no,
                "未指定父构件 ID 且当前设计无可自动绑定的筒节".into(),
            )));
            continue;
        }

        let tag = get_col("tag")
            .map(str::to_string)
            .unwrap_or_else(|| format!("N{line_no}"));

        results.push(Ok(ParsedNozzleRow {
            line: line_no,
            tag,
            parent_id,
            dn,
            angle_deg,
            axial_pos_mm,
            axial_ref: get_col("axial_ref")
                .map(str::to_string)
                .unwrap_or_else(|| defaults.axial_ref.clone()),
            projection_mm,
            flange_standard: get_col("flange_standard")
                .map(str::to_string)
                .unwrap_or_else(|| defaults.flange_standard.clone()),
            pressure_rating: get_col("pressure_rating")
                .map(str::to_string)
                .unwrap_or_else(|| defaults.pressure_rating.clone()),
            facing: get_col("facing")
                .map(str::to_string)
                .unwrap_or_else(|| defaults.facing.clone()),
            material: get_col("material")
                .map(str::to_string)
                .unwrap_or_else(|| defaults.material.clone()),
        }));
    }
    results
}

fn str_opt<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key)
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// `pv-batch-nozzle` 运行时入口：解析 CSV 并逐口容错插入。
pub fn run(params: &Value) -> Result<Value, PluginError> {
    let csv_text = str_opt(params, "csv_text")
        .ok_or_else(|| invalid("csv_text", "请粘贴至少一行管口 CSV 数据"))?;

    let mut defaults = BatchDefaults::default();
    if let Some(pid) = str_opt(params, "default_parent_id") {
        defaults.parent_id = pid.to_string();
    } else if let Ok(snap) = store::load() {
        if let Some(shell) = snap
            .document
            .as_ref()
            .and_then(|d| d.assembly())
            .and_then(|a| a.main_components.iter().find(|c| c.kind == "shell"))
        {
            defaults.parent_id = shell.id.clone();
        }
    }
    if let Some(v) = str_opt(params, "default_flange_standard") {
        defaults.flange_standard = v.to_string();
    }
    if let Some(v) = str_opt(params, "default_pressure_rating") {
        defaults.pressure_rating = v.to_string();
    }
    if let Some(v) = str_opt(params, "default_facing") {
        defaults.facing = v.to_string();
    }
    if let Some(v) = str_opt(params, "default_material") {
        defaults.material = v.to_string();
    }
    if let Some(v) = params.get("default_projection_mm").and_then(|x| x.as_f64()) {
        if v > 0.0 {
            defaults.projection_mm = v;
        }
    }
    if let Some(b) = params.get("with_bolt_holes").and_then(|x| x.as_bool()) {
        defaults.with_bolt_holes = b;
    }
    if let Some(b) = params.get("cut_opening").and_then(|x| x.as_bool()) {
        defaults.cut_opening = b;
    }

    let parsed = parse_csv_nozzles(csv_text, &defaults);
    if parsed.is_empty() {
        return Err(invalid("csv_text", "CSV 中未找到可解析的管口数据行"));
    }

    // Preview 模式：只返回解析校验摘要，不重复触发建模
    if store::is_preview() {
        let mut ok_rows = Vec::new();
        let mut errs = Vec::new();
        for item in parsed {
            match item {
                Ok(r) => ok_rows.push(r),
                Err((line, msg)) => errs.push(json!({ "line": line, "error": msg })),
            }
        }
        return Ok(json!({
            "ok": true,
            "preview": true,
            "total": ok_rows.len() + errs.len(),
            "valid": ok_rows.len(),
            "failed": errs.len(),
            "rows": ok_rows,
            "errors": errs,
        }));
    }

    // 整批共用一个存储事务：循环内 storage.get/set 走内存，结束时一次落盘。
    // 原来每口 4 次 storage 往返，13 口就会吃掉 53 次调用预算。
    store::begin_batch()?;

    let mut inserted = 0usize;
    let mut failed = 0usize;
    let mut skipped = 0usize;
    let mut budget_exhausted = false;
    let mut inserted_comps: Vec<String> = Vec::new();
    let total_rows = parsed.len().max(1) as f32;
    let mut results = Vec::with_capacity(parsed.len());

    for (idx, item) in parsed.into_iter().enumerate() {
        check_cancelled()?;
        control::progress((idx as f32) / total_rows, &format!("批量建模管口 {}/{}", idx + 1, total_rows as usize));
        // 预算已用尽：只登记未执行的行，不再触达宿主，避免整批被 256 硬停丢弃。
        if budget_exhausted {
            match item {
                Err((line, msg)) => {
                    failed += 1;
                    results.push(json!({ "line": line, "ok": false, "error": msg }));
                }
                Ok(row) => {
                    skipped += 1;
                    results.push(json!({
                        "line": row.line,
                        "tag": row.tag,
                        "ok": false,
                        "skipped": true,
                        "error": "本次调用预算不足，未建模；请分批导入这些行",
                    }));
                }
            }
            continue;
        }
        match item {
            Err((line, msg)) => {
                failed += 1;
                results.push(json!({ "line": line, "ok": false, "error": msg }));
            }
            Ok(row) => {
                if store::host_calls_used() + ROW_CALL_PEAK + store::HOST_CALL_RESERVE
                    > store::effective_host_call_limit()
                {
                    budget_exhausted = true;
                    skipped += 1;
                    results.push(json!({
                        "line": row.line,
                        "tag": row.tag,
                        "ok": false,
                        "skipped": true,
                        "error": "本次调用预算不足，未建模；请分批导入这些行",
                    }));
                    continue;
                }
                let req = json!({
                    "parent_id": row.parent_id,
                    "dn": row.dn,
                    "tag": row.tag,
                    "angle_deg": row.angle_deg,
                    "axial_pos_mm": row.axial_pos_mm,
                    "axial_ref": row.axial_ref,
                    "projection_mm": row.projection_mm,
                    "flange_standard": row.flange_standard,
                    "pressure_rating": row.pressure_rating,
                    "facing": row.facing,
                    "material": row.material,
                    "with_flange": true,
                    "with_bolt_holes": defaults.with_bolt_holes,
                    "cut_opening": defaults.cut_opening,
                });
                match try_with_rollback(|| insert_nozzle(&req))? {
                    Ok(reply) => {
                        inserted += 1;
                        if let Some(cname) = reply
                            .get("component")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                        {
                            inserted_comps.push(cname.to_string());
                        }
                        results.push(json!({
                            "line": row.line,
                            "tag": row.tag,
                            "ok": true,
                            "id": reply.get("id").cloned().unwrap_or(Value::Null),
                            "x_mm": reply.get("x_mm").cloned().unwrap_or(Value::Null),
                        }));
                    }
                    Err(e) => {
                        failed += 1;
                        results.push(json!({
                            "line": row.line,
                            "tag": row.tag,
                            "ok": false,
                            "error": format!("{e:?}"),
                        }));
                    }
                }
            }
        }
    }

    // 立式容器/塔器批量导入的管口同步绕 Y 轴旋转至 +Z 轴并补写 abs_z_mm / elevation_mm 元数据。
    if !inserted_comps.is_empty() {
        if let Ok(mut doc) = store::open(None) {
            let is_vert = doc
                .assembly()
                .map(|a| a.orientation.eq_ignore_ascii_case("vertical"))
                .unwrap_or(false);
            if is_vert {
                crate::reconcile::rotate_components_to_vertical(&inserted_comps, None)?;
                if crate::reconcile::sync_vertical_z_metadata(&mut doc) {
                    store::save(&mut doc)?;
                }
            }
        }
    }

    // 整批只在这里写一次盘；修订号被并发改动时整批拒绝，交由宿主丢弃本次几何。
    let revision = store::commit_batch()?;

    Ok(json!({
        "ok": inserted > 0 || (failed == 0 && skipped == 0),
        "preview": false,
        "total": inserted + failed + skipped,
        "inserted": inserted,
        "failed": failed,
        "skipped": skipped,
        "data_revision": revision,
        "warning": if skipped > 0 {
            Some(format!(
                "宿主调用预算不足，{skipped} 个管口未建模；已完成的 {inserted} 个已保存，请分批导入剩余行"
            ))
        } else {
            None
        },
        "results": results,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_csv_with_chinese_and_english_headers_and_fault_tolerance() {
        let csv = "\
# 注释行
位号,公称直径,方位角,轴向位置,外伸长度,压力等级
N1,DN100,0,1000,250,PN16
N2,150,90°,2000,300,PN25
BAD,9999,0,1500,200,PN16
N3,50,180,3000,,
";
        let d = BatchDefaults {
            parent_id: "shell_1".into(),
            ..Default::default()
        };
        let rows = parse_csv_nozzles(csv, &d);
        assert_eq!(rows.len(), 4);
        assert!(rows[0].is_ok());
        assert_eq!(rows[0].as_ref().unwrap().dn, 100.0);
        assert_eq!(rows[1].as_ref().unwrap().angle_deg, 90.0);
        assert!(rows[2].is_err());
        assert!(rows[3].is_ok());
        assert_eq!(rows[3].as_ref().unwrap().projection_mm, 200.0);
    }
}
