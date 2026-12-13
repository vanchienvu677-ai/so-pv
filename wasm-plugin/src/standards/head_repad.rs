//! 封头与开孔补强圈标准（GB/T 25198-2023 / NB/T 11025-2022《补强圈》）。

/// NB/T 11025-2022《补强圈》附录 A 表 A.1 开孔补强圈标准外径 D2（mm），按接管 DN 查表（DN50~DN600）。
pub fn repad_standard_od(dn: f64) -> Option<f64> {
    // (dn, D2_mm) — NB/T 11025-2022《补强圈》表 A.1 标准外径 D2（共 16 档，不含 DN550）
    const TABLE: &[(f64, f64)] = &[
        (50.0, 130.0),
        (65.0, 160.0),
        (80.0, 180.0),
        (100.0, 200.0),
        (125.0, 250.0),
        (150.0, 300.0),
        (175.0, 350.0),
        (200.0, 400.0),
        (225.0, 440.0),
        (250.0, 480.0),
        (300.0, 550.0),
        (350.0, 620.0),
        (400.0, 680.0),
        (450.0, 760.0),
        (500.0, 840.0),
        (600.0, 980.0),
    ];
    TABLE
        .iter()
        .find(|(d, _)| (*d - dn).abs() < 1e-6)
        .map(|(_, d2)| *d2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nbt11025_2022_table_a1_matches_official_pdf() {
        assert_eq!(repad_standard_od(50.0), Some(130.0));
        assert_eq!(repad_standard_od(150.0), Some(300.0));
        assert_eq!(repad_standard_od(200.0), Some(400.0));
        assert_eq!(repad_standard_od(600.0), Some(980.0));
        assert_eq!(repad_standard_od(550.0), None);
    }
}
