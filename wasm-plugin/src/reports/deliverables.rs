//! 交付与报价输出：报价估算单、零件标签、A4 打印资料包（HTML 可直接在浏览器打印为 PDF）。

use super::bom::build_bom;
use super::drawing_sheet::build_drawing_sheet;
use super::format::{csv_escape, round2, BomRow};
use crate::craft::plugin::types::PluginError;
use crate::schema::Document;
use crate::store;
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize)]
struct QuoteRow {
    item_no: usize,
    id: String,
    category: String,
    name: String,
    spec: String,
    material: String,
    qty: u32,
    total_mass_kg: f64,
    basis: String,
    unit_price_per_kg: f64,
    material_cost: f64,
    purchased_cost: f64,
    fabrication_cost: f64,
    amount: f64,
}

#[derive(Debug, Clone)]
struct Pricing {
    material_price_per_kg: f64,
    purchased_price_per_kg: f64,
    fabrication_per_kg: f64,
    freight_yuan: f64,
    management_pct: f64,
    profit_pct: f64,
    tax_pct: f64,
}

fn num_param(params: &Value, key: &str, default: f64) -> f64 {
    let v = match params.get(key) {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(default),
        Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(default),
        _ => default,
    };
    if v.is_finite() && v >= 0.0 {
        v
    } else {
        default
    }
}

fn bool_param(params: &Value, key: &str, default: bool) -> bool {
    params.get(key).and_then(|v| v.as_bool()).unwrap_or(default)
}

fn pricing(params: &Value) -> Pricing {
    Pricing {
        material_price_per_kg: num_param(params, "material_price_per_kg", 6.0),
        purchased_price_per_kg: num_param(params, "purchased_price_per_kg", 18.0),
        fabrication_per_kg: num_param(params, "fabrication_per_kg", 4.0),
        freight_yuan: num_param(params, "freight_yuan", 0.0),
        management_pct: num_param(params, "management_pct", 10.0),
        profit_pct: num_param(params, "profit_pct", 12.0),
        tax_pct: num_param(params, "tax_pct", 13.0),
    }
}

fn is_purchased(category: &str) -> bool {
    matches!(
        category,
        "法兰" | "盲板法兰" | "设备法兰" | "垫片" | "紧固件" | "外购传动件"
    )
}

fn is_purchased_row(r: &BomRow) -> bool {
    if is_purchased(&r.category) {
        return true;
    }
    // 附件类中属于标准外购的安全附件/仪表/对焊管件按外购件计价，避免错按自制材料+制作计价
    if r.category == "附件" {
        let n = r.name.as_str();
        return n.contains("安全阀")
            || n.contains("爆破片")
            || n.contains("呼吸阀")
            || n.contains("阻火器")
            || n.contains("视镜")
            || n.contains("液位计")
            || n.contains("弯头")
            || n.contains("三通")
            || n.contains("异径管")
            || n.contains("管帽")
            || n.contains("盲板");
    }
    false
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn bom_rows(bom: &Value) -> Vec<BomRow> {
    serde_json::from_value(bom.get("rows").cloned().unwrap_or_else(|| json!([])))
        .unwrap_or_default()
}

pub fn build_quote(doc: &Document, params: &Value) -> Value {
    let include_fasteners = bool_param(params, "include_fasteners", true);
    let bom = build_bom(doc, include_fasteners);
    quote_from_bom(doc, &bom, params)
}

fn quote_from_bom(doc: &Document, bom: &Value, params: &Value) -> Value {
    let p = pricing(params);
    let rows = bom_rows(bom);
    let mut quote_rows: Vec<QuoteRow> = Vec::with_capacity(rows.len());
    let mut material_cost_total = 0.0f64;
    let mut purchased_cost_total = 0.0f64;
    let mut fabrication_cost_total = 0.0f64;

    for r in &rows {
        let mass = r.total_mass_kg.max(0.0);
        let purchased = is_purchased_row(r);
        let (basis, unit_price, material_cost, purchased_cost, fabrication_cost) = if purchased {
            (
                "外购件",
                p.purchased_price_per_kg,
                0.0,
                round2(mass * p.purchased_price_per_kg),
                0.0,
            )
        } else {
            (
                "材料+制作",
                p.material_price_per_kg,
                round2(mass * p.material_price_per_kg),
                0.0,
                round2(mass * p.fabrication_per_kg),
            )
        };
        let amount = round2(material_cost + purchased_cost + fabrication_cost);
        material_cost_total += material_cost;
        purchased_cost_total += purchased_cost;
        fabrication_cost_total += fabrication_cost;
        quote_rows.push(QuoteRow {
            item_no: r.item_no,
            id: r.id.clone(),
            category: r.category.clone(),
            name: r.name.clone(),
            spec: r.spec.clone(),
            material: r.material.clone(),
            qty: r.qty,
            total_mass_kg: round2(mass),
            basis: basis.to_string(),
            unit_price_per_kg: unit_price,
            material_cost,
            purchased_cost,
            fabrication_cost,
            amount,
        });
    }

    let material_cost_total = round2(material_cost_total);
    let purchased_cost_total = round2(purchased_cost_total);
    let fabrication_cost_total = round2(fabrication_cost_total);
    let freight = round2(p.freight_yuan);
    let direct_cost =
        round2(material_cost_total + purchased_cost_total + fabrication_cost_total + freight);
    let management_fee = round2(direct_cost * p.management_pct / 100.0);
    let profit = round2((direct_cost + management_fee) * p.profit_pct / 100.0);
    let before_tax_total = round2(direct_cost + management_fee + profit);
    let tax = round2(before_tax_total * p.tax_pct / 100.0);
    let total_price = round2(before_tax_total + tax);

    let mut csv_lines = vec![
        "序号,编号,类别,名称,规格,材质,数量,总重(kg),计价方式,单价(元/kg),材料费(元),外购件费(元),制作费(元),小计(元)".to_string(),
    ];
    for r in &quote_rows {
        csv_lines.push(format!(
            "{},{},{},{},{},{},{},{:.2},{},{:.2},{:.2},{:.2},{:.2},{:.2}",
            r.item_no,
            csv_escape(&r.id),
            csv_escape(&r.category),
            csv_escape(&r.name),
            csv_escape(&r.spec),
            csv_escape(&r.material),
            r.qty,
            r.total_mass_kg,
            csv_escape(&r.basis),
            r.unit_price_per_kg,
            r.material_cost,
            r.purchased_cost,
            r.fabrication_cost,
            r.amount,
        ));
    }

    let mut md = vec![
        "### 报价估算汇总".to_string(),
        String::new(),
        "| 项目 | 金额（元） |".to_string(),
        "| :--- | ---: |".to_string(),
        format!(
            "| 材料费（按 {:.2} 元/kg） | {:.2} |",
            p.material_price_per_kg, material_cost_total
        ),
        format!(
            "| 外购件费（按 {:.2} 元/kg） | {:.2} |",
            p.purchased_price_per_kg, purchased_cost_total
        ),
        format!(
            "| 制作费（按 {:.2} 元/kg） | {:.2} |",
            p.fabrication_per_kg, fabrication_cost_total
        ),
        format!("| 运费 | {:.2} |", freight),
        format!("| 直接成本小计 | {:.2} |", direct_cost),
        format!(
            "| 管理费（{:.1}%） | {:.2} |",
            p.management_pct, management_fee
        ),
        format!("| 利润（{:.1}%） | {:.2} |", p.profit_pct, profit),
        format!("| 税前合计 | {:.2} |", before_tax_total),
        format!("| 税额（{:.1}%） | {:.2} |", p.tax_pct, tax),
        format!("| **含税总价** | **{:.2}** |", total_price),
        String::new(),
        "### 分项报价".to_string(),
        String::new(),
        "| 序号 | 名称 | 规格 | 数量 | 总重(kg) | 计价方式 | 小计（元） |".to_string(),
        "| ---: | :--- | :--- | ---: | ---: | :--- | ---: |".to_string(),
    ];
    for r in &quote_rows {
        md.push(format!(
            "| {} | {} | {} | {} | {:.2} | {} | {:.2} |",
            r.item_no, r.name, r.spec, r.qty, r.total_mass_kg, r.basis, r.amount
        ));
    }
    md.push(String::new());
    md.push("> 说明：本报价按 BOM 重量与设定费率估算，外购件（法兰、垫片、紧固件、外购传动件）按外购件重量单价计取；实际价格以询价、材料牌号和工时为准。".to_string());

    json!({
        "ok": true,
        "kind": "quote",
        "vessel_tag": doc.tech_spec.vessel_tag,
        "vessel_name": doc.tech_spec.vessel_name,
        "pricing": {
            "material_price_per_kg": p.material_price_per_kg,
            "purchased_price_per_kg": p.purchased_price_per_kg,
            "fabrication_per_kg": p.fabrication_per_kg,
            "freight_yuan": freight,
            "management_pct": p.management_pct,
            "profit_pct": p.profit_pct,
            "tax_pct": p.tax_pct,
        },
        "row_count": quote_rows.len(),
        "rows": quote_rows,
        "material_cost": material_cost_total,
        "purchased_cost": purchased_cost_total,
        "fabrication_cost": fabrication_cost_total,
        "freight": freight,
        "direct_cost": direct_cost,
        "management_fee": management_fee,
        "profit": profit,
        "before_tax_total": before_tax_total,
        "tax": tax,
        "total_price": total_price,
        "csv": csv_lines.join("\n"),
        "markdown": md.join("\n"),
    })
}

const LABEL_STYLE: &str = r#"
@page { size: A4; margin: 8mm; }
* { box-sizing: border-box; }
body { margin: 0; font-family: "PingFang SC", "Microsoft YaHei", "Noto Sans CJK SC", sans-serif; color: #111; }
.toolbar { padding: 8mm 8mm 0; font-size: 12px; color: #555; }
.sheet { display: grid; grid-template-columns: 1fr 1fr; gap: 4mm; padding: 8mm; }
.label { border: 0.4mm solid #222; border-radius: 2mm; padding: 3mm 3.5mm; min-height: 58mm; break-inside: avoid; page-break-inside: avoid; display: flex; flex-direction: column; justify-content: space-between; }
.label-head { display: flex; justify-content: space-between; align-items: baseline; border-bottom: 0.3mm solid #222; padding-bottom: 1.5mm; margin-bottom: 2mm; }
.label-vessel { font-size: 11px; font-weight: 700; }
.label-no { font-size: 11px; font-weight: 700; white-space: nowrap; }
.label-name { font-size: 16px; font-weight: 700; line-height: 1.25; }
.label-spec { font-size: 12px; margin-top: 1mm; line-height: 1.35; }
.label-meta { display: flex; justify-content: space-between; gap: 2mm; font-size: 10.5px; margin-top: 2mm; border-top: 0.2mm dashed #777; padding-top: 1.5mm; }
@media print { .noprint { display: none !important; } body { -webkit-print-color-adjust: exact; print-color-adjust: exact; } }
"#;

fn labels_fragment(rows: &[BomRow], tag: &str, name: &str) -> String {
    let mut html = String::from(r#"<div class="sheet">"#);
    for r in rows {
        let vessel = if tag.trim().is_empty() {
            name.to_string()
        } else if name.trim().is_empty() {
            tag.to_string()
        } else {
            format!("{tag} · {name}")
        };
        let qty = if r.qty > 1 {
            format!(" × {}", r.qty)
        } else {
            String::new()
        };
        html.push_str(&format!(
            r#"<div class="label"><div><div class="label-head"><span class="label-vessel">{}</span><span class="label-no">#{:02}</span></div><div class="label-name">{}</div><div class="label-spec">规格：{}{}</div><div class="label-spec">材质：{}</div></div><div class="label-meta"><span>标准：{}</span><span>编号：{}</span></div></div>"#,
            esc(&vessel),
            r.item_no,
            esc(&r.name),
            esc(&r.spec),
            esc(&qty),
            esc(&r.material),
            esc(if r.standard.is_empty() { "—" } else { &r.standard }),
            esc(&r.id),
        ));
    }
    html.push_str("</div>");
    html
}

pub fn build_labels(doc: &Document, params: &Value) -> Value {
    let include_fasteners = bool_param(params, "include_fasteners", true);
    let bom = build_bom(doc, include_fasteners);
    labels_from_bom(doc, &bom)
}

fn labels_from_bom(doc: &Document, bom: &Value) -> Value {
    let rows = bom_rows(bom);
    let tag = doc.tech_spec.vessel_tag.as_str();
    let name = doc.tech_spec.vessel_name.as_str();
    let vessel = if tag.trim().is_empty() {
        name.to_string()
    } else if name.trim().is_empty() {
        tag.to_string()
    } else {
        format!("{tag} · {name}")
    };

    let mut csv_lines =
        vec!["序号,设备位号,设备名称,编号,类别,名称,规格,标准号,材质,数量".to_string()];
    let mut md_lines = vec![
        format!("### 零件标签（共 {} 张）", rows.len()),
        String::new(),
        "| 序号 | 名称 | 规格 | 材质 | 数量 | 编号 |".to_string(),
        "| ---: | :--- | :--- | :--- | ---: | :--- |".to_string(),
    ];
    for r in &rows {
        csv_lines.push(format!(
            "{},{},{},{},{},{},{},{},{},{}",
            r.item_no,
            csv_escape(tag),
            csv_escape(name),
            csv_escape(&r.id),
            csv_escape(&r.category),
            csv_escape(&r.name),
            csv_escape(&r.spec),
            csv_escape(&r.standard),
            csv_escape(&r.material),
            r.qty,
        ));
        md_lines.push(format!(
            "| {} | {} | {} | {} | {} | {} |",
            r.item_no, r.name, r.spec, r.material, r.qty, r.id
        ));
    }

    let fragment = labels_fragment(&rows, tag, name);
    let html = format!(
        "<!doctype html>\n<html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><title>{} 零件标签</title><style>{}</style></head><body><div class=\"toolbar noprint\">浏览器菜单选择「打印 → 另存为 PDF」即可输出 A4 标签页。</div>{}</body></html>",
        esc(&vessel), LABEL_STYLE, fragment
    );

    json!({
        "ok": true,
        "kind": "labels",
        "vessel_tag": doc.tech_spec.vessel_tag,
        "vessel_name": doc.tech_spec.vessel_name,
        "label_count": rows.len(),
        "rows": rows.iter().map(|r| json!({
            "item_no": r.item_no,
            "id": r.id,
            "category": r.category,
            "name": r.name,
            "spec": r.spec,
            "standard": r.standard,
            "material": r.material,
            "qty": r.qty,
        })).collect::<Vec<_>>(),
        "csv": csv_lines.join("\n"),
        "markdown": md_lines.join("\n"),
        "html": html,
    })
}

/// 行内 Markdown：先做 HTML 转义，再把成对的 `**...**` 转成粗体。
fn inline_md(text: &str) -> String {
    let escaped = esc(text);
    let parts: Vec<&str> = escaped.split("**").collect();
    if parts.len() < 3 {
        return escaped;
    }
    let mut out = String::with_capacity(escaped.len() + 16);
    for (i, part) in parts.iter().enumerate() {
        if i % 2 == 1 {
            out.push_str("<strong>");
            out.push_str(part);
            out.push_str("</strong>");
        } else {
            out.push_str(part);
        }
    }
    out
}

/// 把报告里的 Markdown 子集（标题、表格、段落、行内粗体）转成打印用 HTML。
fn md_to_html(md: &str) -> String {
    let mut html = String::new();
    let mut table: Vec<Vec<String>> = Vec::new();
    let mut in_table = false;

    fn flush_table(html: &mut String, table: &mut Vec<Vec<String>>) {
        if table.is_empty() {
            return;
        }
        html.push_str("<table>");
        let mut rows = table.iter();
        if let Some(head) = rows.next() {
            html.push_str("<thead><tr>");
            for cell in head {
                html.push_str(&format!("<th>{}</th>", inline_md(cell)));
            }
            html.push_str("</tr></thead><tbody>");
        }
        for row in rows {
            // 跳过 Markdown 表格分隔行（--- / :--- / ---:）
            if row
                .iter()
                .all(|c| !c.trim().is_empty() && c.trim().chars().all(|ch| matches!(ch, '-' | ':')))
            {
                continue;
            }
            html.push_str("<tr>");
            for cell in row {
                html.push_str(&format!("<td>{}</td>", inline_md(cell)));
            }
            html.push_str("</tr>");
        }
        html.push_str("</tbody></table>");
        table.clear();
    }

    for line in md.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('|') && trimmed.ends_with('|') {
            let cells: Vec<String> = trimmed
                .trim_matches('|')
                .split('|')
                .map(|c| c.trim().to_string())
                .collect();
            table.push(cells);
            in_table = true;
            continue;
        }
        if in_table {
            flush_table(&mut html, &mut table);
            in_table = false;
        }
        if let Some(rest) = trimmed.strip_prefix("### ") {
            html.push_str(&format!("<h3>{}</h3>", inline_md(rest)));
        } else if let Some(rest) = trimmed.strip_prefix("## ") {
            html.push_str(&format!("<h2>{}</h2>", inline_md(rest)));
        } else if let Some(rest) = trimmed.strip_prefix("# ") {
            html.push_str(&format!("<h1>{}</h1>", inline_md(rest)));
        } else if trimmed.starts_with('>') {
            let text = trimmed.trim_start_matches('>').trim();
            html.push_str(&format!("<p class=\"note\">{}</p>", inline_md(text)));
        } else if !trimmed.is_empty() {
            html.push_str(&format!("<p>{}</p>", inline_md(trimmed)));
        }
    }
    if in_table {
        flush_table(&mut html, &mut table);
    }
    html
}

fn strength_markdown(strength: &Value) -> String {
    let has_pressure = strength["has_design_pressure"].as_bool().unwrap_or(false);
    let checked_mains = strength["checked_mains"].as_u64().unwrap_or(0);
    let checked_flanges = strength["checked_flanges"].as_u64().unwrap_or(0);
    let errors = strength["error_count"].as_u64().unwrap_or(0);
    let warnings = strength["warning_count"].as_u64().unwrap_or(0);
    let mut md = vec![
        "### 强度校核摘要（GB/T 150.3-2024 设计辅助初筛）".to_string(),
        String::new(),
    ];
    if !has_pressure {
        md.push("未填写设计压力，未执行内压壁厚与法兰超压筛查；正式计算请以 SW6 / PV Elite 计算书为准。".to_string());
        return md.join("\n");
    }
    md.push("| 项目 | 结果 |".to_string());
    md.push("| :--- | :--- |".to_string());
    md.push(format!(
        "| 设计压力 / 温度 | {:.2} MPa / {:.1} °C |",
        strength["design_pressure_mpa"].as_f64().unwrap_or(0.0),
        strength["design_temp_c"].as_f64().unwrap_or(0.0)
    ));
    md.push(format!("| 主受压元件检查 | {} 项 |", checked_mains));
    md.push(format!("| 法兰检查 | {} 项 |", checked_flanges));
    md.push(format!("| 错误 / 警告 | {} / {} |", errors, warnings));
    if let Some(p) = strength["min_required_test_pressure_mpa"].as_f64() {
        md.push(format!("| 最小耐压试验压力 | {:.2} MPa |", p));
    }
    if let Some(findings) = strength["findings"].as_array() {
        if !findings.is_empty() {
            md.push(String::new());
            for f in findings {
                let level = match f["severity"].as_str().unwrap_or("warning") {
                    "error" => "错误",
                    _ => "警告",
                };
                md.push(format!(
                    "- [{}] {}：{}",
                    level,
                    f["item"].as_str().unwrap_or(""),
                    f["message"].as_str().unwrap_or(""),
                ));
            }
        }
    }
    md.push(String::new());
    md.push("> 说明：本摘要为设计辅助初筛，不替代法定强度计算书。".to_string());
    md.join("\n")
}

const REPORT_STYLE: &str = r#"
@page { size: A4; margin: 12mm; }
* { box-sizing: border-box; }
body { margin: 0 auto; max-width: 190mm; font-family: "PingFang SC", "Microsoft YaHei", "Noto Sans CJK SC", sans-serif; color: #111; line-height: 1.45; }
h1 { font-size: 20px; text-align: center; margin: 0 0 2mm; }
h2 { font-size: 15px; border-bottom: 0.5mm solid #222; padding-bottom: 1.2mm; margin: 6mm 0 2mm; }
h3 { font-size: 13px; margin: 4mm 0 1.5mm; }
p { margin: 1.5mm 0; font-size: 11px; }
p.note { color: #555; font-size: 9.5px; }
table { width: 100%; border-collapse: collapse; margin: 1.5mm 0 3mm; font-size: 9.5px; }
th, td { border: 0.25mm solid #555; padding: 1mm 1.2mm; text-align: left; vertical-align: top; word-break: break-word; }
th { background: #eee; font-weight: 700; }
thead { display: table-header-group; }
tr { page-break-inside: avoid; }
.page-break { page-break-before: always; break-before: page; margin-top: 0; }
.sheet { display: grid; grid-template-columns: 1fr 1fr; gap: 4mm; margin-top: 3mm; }
.label { border: 0.4mm solid #222; border-radius: 2mm; padding: 3mm 3.5mm; min-height: 58mm; break-inside: avoid; page-break-inside: avoid; display: flex; flex-direction: column; justify-content: space-between; }
.label-head { display: flex; justify-content: space-between; align-items: baseline; border-bottom: 0.3mm solid #222; padding-bottom: 1.5mm; margin-bottom: 2mm; }
.label-vessel { font-size: 11px; font-weight: 700; }
.label-no { font-size: 11px; font-weight: 700; white-space: nowrap; }
.label-name { font-size: 16px; font-weight: 700; line-height: 1.25; }
.label-spec { font-size: 12px; margin-top: 1mm; line-height: 1.35; }
.label-meta { display: flex; justify-content: space-between; gap: 2mm; font-size: 10.5px; margin-top: 2mm; border-top: 0.2mm dashed #777; padding-top: 1.5mm; }
.toolbar { padding: 3mm 0; font-size: 11px; color: #555; }
@media print { .noprint { display: none !important; } body { max-width: none; } }
"#;

pub fn build_print_pack(doc: &Document, params: &Value) -> Value {
    let include_nozzle_table = bool_param(params, "include_nozzle_table", true);
    let include_quote = bool_param(params, "include_quote", true);
    let include_labels = bool_param(params, "include_labels", true);

    let drawing = build_drawing_sheet(doc, params);
    let quote = quote_from_bom(doc, &drawing["bom"], params);
    let labels = labels_from_bom(doc, &drawing["bom"]);

    let tag = doc.tech_spec.vessel_tag.as_str();
    let name = doc.tech_spec.vessel_name.as_str();
    let title = if tag.trim().is_empty() {
        format!("{name} 制造与报价资料包")
    } else if name.trim().is_empty() {
        format!("{tag} 制造与报价资料包")
    } else {
        format!("{tag} · {name} 制造与报价资料包")
    };

    let mut html = String::new();
    html.push_str(&format!(
        "<!doctype html>\n<html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><title>{}</title><style>{}</style></head><body>",
        esc(&title), REPORT_STYLE
    ));
    html.push_str("<div class=\"toolbar noprint\">浏览器菜单选择「打印 → 另存为 PDF」即可输出 A4 打印版资料包。</div>");
    html.push_str(&format!("<h1>{}</h1>", esc(&title)));
    html.push_str(&md_to_html(
        drawing["tech_spec_markdown"].as_str().unwrap_or(""),
    ));
    if include_nozzle_table {
        html.push_str("<h2>管口表</h2>");
        html.push_str(&md_to_html(
            drawing["nozzle_table"]["markdown"].as_str().unwrap_or(""),
        ));
    }
    html.push_str("<h2>强度校核摘要</h2>");
    let strength_md = strength_markdown(&drawing["strength_check"]);
    html.push_str(&md_to_html(&strength_md));
    html.push_str("<h2>设备零部件明细表（BOM）</h2>");
    html.push_str(&md_to_html(
        drawing["bom"]["markdown"].as_str().unwrap_or(""),
    ));
    if include_quote {
        html.push_str("<h2>报价估算</h2>");
        html.push_str(&md_to_html(quote["markdown"].as_str().unwrap_or("")));
    }
    if include_labels {
        html.push_str("<h2 class=\"page-break\">零件标签（A4 不干胶/打印裁剪）</h2>");
        html.push_str(&labels_fragment(&bom_rows(&drawing["bom"]), tag, name));
    }
    html.push_str("</body></html>");

    let mut md = format!(
        "# 压力容器制造与报价资料包\n\n{}\n\n{}\n\n",
        drawing["markdown"].as_str().unwrap_or(""),
        strength_md
    );
    if include_quote {
        md.push_str("\n\n");
        md.push_str(quote["markdown"].as_str().unwrap_or(""));
    }
    if include_labels {
        md.push_str("\n\n");
        md.push_str(labels["markdown"].as_str().unwrap_or(""));
    }

    json!({
        "ok": true,
        "kind": "print_pack",
        "vessel_tag": doc.tech_spec.vessel_tag,
        "vessel_name": doc.tech_spec.vessel_name,
        "include_nozzle_table": include_nozzle_table,
        "include_quote": include_quote,
        "include_labels": include_labels,
        "label_count": labels["label_count"],
        "total_price": quote["total_price"],
        "quote_summary": {
            "material_cost": quote["material_cost"],
            "purchased_cost": quote["purchased_cost"],
            "fabrication_cost": quote["fabrication_cost"],
            "freight": quote["freight"],
            "direct_cost": quote["direct_cost"],
            "management_fee": quote["management_fee"],
            "profit": quote["profit"],
            "before_tax_total": quote["before_tax_total"],
            "tax": quote["tax"],
            "total_price": quote["total_price"],
        },
        "html": html,
        "markdown": md,
    })
}

pub fn run_quote(params: &Value) -> Result<Value, PluginError> {
    let snap = store::load()?;
    let doc = snap.document.unwrap_or_default();
    Ok(build_quote(&doc, params))
}

pub fn run_labels(params: &Value) -> Result<Value, PluginError> {
    let snap = store::load()?;
    let doc = snap.document.unwrap_or_default();
    Ok(build_labels(&doc, params))
}

pub fn run_print_pack(params: &Value) -> Result<Value, PluginError> {
    let snap = store::load()?;
    let doc = snap.document.unwrap_or_default();
    Ok(build_print_pack(&doc, params))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{Attachment, MainComponent};
    use serde_json::json;

    fn sample_doc() -> Document {
        let mut doc = Document::default();
        doc.tech_spec.vessel_tag = "V-201".into();
        doc.tech_spec.vessel_name = "缓冲罐".into();
        doc.tech_spec.vessel_category = "II".into();
        let a = doc.assembly_mut();
        a.main_components.push(MainComponent {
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
            extra: Default::default(),
        });
        a.attachments.push(Attachment {
            id: "n1".into(),
            kind: "nozzle_manhole".into(),
            parent_id: Some("shell_1".into()),
            component: Some("N1".into()),
            params: json!({
                "tag": "N1",
                "dn": 100.0,
                "pipe_series": "A",
                "pipe_od_mm": 114.3,
                "pipe_thickness_mm": 6.0,
                "flange_standard": "HG/T 20615-2009",
                "pressure_rating": "Class 150",
                "flange_type": "WN",
                "facing": "RF",
                "material": "S30408",
                "angle_deg": 90.0,
                "axial_pos_mm": 1500.0,
                "axial_ref": "left_tl",
                "projection_mm": 250.0
            })
            .as_object()
            .cloned()
            .unwrap(),
            extra: Default::default(),
        });
        doc
    }

    #[test]
    fn quote_totals_add_up_and_respect_rates() {
        let doc = sample_doc();
        let quote = build_quote(
            &doc,
            &json!({
                "material_price_per_kg": 10.0,
                "purchased_price_per_kg": 20.0,
                "fabrication_per_kg": 5.0,
                "freight_yuan": 100.0,
                "management_pct": 10.0,
                "profit_pct": 10.0,
                "tax_pct": 13.0
            }),
        );
        assert_eq!(quote["ok"], json!(true));
        assert_eq!(quote["kind"], json!("quote"));
        let material = quote["material_cost"].as_f64().unwrap();
        let purchased = quote["purchased_cost"].as_f64().unwrap();
        let fabrication = quote["fabrication_cost"].as_f64().unwrap();
        let direct = quote["direct_cost"].as_f64().unwrap();
        assert!((direct - (material + purchased + fabrication + 100.0)).abs() < 0.05);
        let before_tax = quote["before_tax_total"].as_f64().unwrap();
        let total = quote["total_price"].as_f64().unwrap();
        assert!((total - before_tax * 1.13).abs() < 0.05);
        assert!(quote["csv"].as_str().unwrap().contains("计价方式"));
        assert!(quote["markdown"].as_str().unwrap().contains("含税总价"));
    }

    #[test]
    fn labels_html_contains_vessel_and_part_spec() {
        let doc = sample_doc();
        let labels = build_labels(&doc, &json!({ "include_fasteners": false }));
        assert_eq!(labels["ok"], json!(true));
        assert!(labels["label_count"].as_u64().unwrap() >= 1);
        let html = labels["html"].as_str().unwrap();
        assert!(html.contains("V-201"));
        assert!(html.contains("缓冲罐"));
        assert!(html.contains("筒节"));
        assert!(html.contains("@page"));
        assert!(labels["csv"].as_str().unwrap().contains("设备位号"));
    }

    #[test]
    fn print_pack_contains_all_sections_and_print_css() {
        let doc = sample_doc();
        let pack = build_print_pack(
            &doc,
            &json!({
                "include_fasteners": false,
                "include_nozzle_table": true,
                "include_quote": true,
                "include_labels": true
            }),
        );
        assert_eq!(pack["ok"], json!(true));
        assert_eq!(pack["kind"], json!("print_pack"));
        let html = pack["html"].as_str().unwrap();
        for needle in [
            "设计技术特性表",
            "管口表",
            "设备零部件明细表",
            "报价估算",
            "零件标签",
            "@page",
        ] {
            assert!(html.contains(needle), "打印资料包缺少内容：{needle}");
        }
        assert!(pack["markdown"].as_str().unwrap().contains("含税总价"));
    }

    #[test]
    fn purchased_classification_covers_blind_vessel_flange_and_safety_accessories() {
        let mk = |category: &str, name: &str| BomRow {
            item_no: 1,
            id: "x".into(),
            category: category.into(),
            name: name.into(),
            spec: String::new(),
            standard: String::new(),
            material: String::new(),
            qty: 1,
            unit_mass_kg: 1.0,
            total_mass_kg: 1.0,
            blank_note: String::new(),
        };
        assert!(is_purchased_row(&mk("盲板法兰", "N1 盲板法兰")));
        assert!(is_purchased_row(&mk("设备法兰", "容器设备法兰")));
        assert!(is_purchased_row(&mk("附件", "弹簧安全阀")));
        assert!(is_purchased_row(&mk("附件", "带颈视镜")));
        assert!(!is_purchased_row(&mk("附件", "操作平台")));
        assert!(!is_purchased_row(&mk("主构件", "筒节")));
    }
}
